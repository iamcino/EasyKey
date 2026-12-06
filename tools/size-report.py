#!/usr/bin/env python3
"""Read an existing x64 PE and MSVC map. No build or third-party packages required."""
import argparse
import collections
import datetime
import hashlib
from pathlib import Path
import re
import struct


def report(exe, map_path):
    data = exe.read_bytes()
    def u16(p): return struct.unpack_from('<H', data, p)[0]
    def u32(p): return struct.unpack_from('<I', data, p)[0]
    pe = u32(0x3c)
    if data[pe:pe+4] != b'PE\0\0' or u16(pe+24) != 0x20b:
        raise ValueError('Expected PE32+ executable')
    opt = pe+24
    base = struct.unpack_from('<Q', data, opt+24)[0]
    sections = []
    for i in range(u16(pe+6)):
        p = opt + u16(pe+20) + i*40
        name = data[p:p+8].rstrip(b'\0').decode('ascii')
        vs, va, raw, ptr = struct.unpack_from('<IIII', data, p+8)
        sections.append(dict(name=name, vs=vs, va=va, raw=raw, ptr=ptr))
    def section(rva):
        return next(s for s in sections if s['va'] <= rva < s['va']+max(s['vs'], s['raw']))
    def offset(rva):
        s = section(rva)
        return s['ptr']+rva-s['va']
    def cstr(p): return data[p:data.index(b'\0', p)].decode('ascii', errors='replace')
    def directory(n): return struct.unpack_from('<II', data, opt+112+8*n)
    mapping = map_path.read_text(encoding='utf-8', errors='replace')
    symbols = collections.defaultdict(list)
    for line in mapping.splitlines():
        m = re.match(r'\s+[0-9A-Fa-f]{4}:[0-9A-Fa-f]{8,16}\s+(\S+)\s+([0-9A-Fa-f]{16})\s+(.*)', line)
        if m:
            rva = int(m[2],16)-base
            try: section(rva)
            except StopIteration: continue
            symbols[rva].append((m[1],m[3]))
    out = ['# Release size attribution', '', f'Artifact: `{exe.name}`. Map: `{map_path.name}`.',
           f'File size: {len(data):,} bytes. SHA256: `{hashlib.sha256(data).hexdigest()}`.',
           f'Artifact modification time (UTC): {datetime.datetime.fromtimestamp(exe.stat().st_mtime, datetime.timezone.utc).isoformat()}.', '',
           '## Sections', '', '| Section | Virtual bytes | File bytes |', '|---|---:|---:|']
    for s in sections: out.append(f"| {s['name']} | {s['vs']:,} | {s['raw']:,} |")
    raw_sum = sum(s['raw'] for s in sections)
    out += ['', f'Section file bytes {raw_sum:,} + headers/gaps/overlay {len(data)-raw_sum:,} = {len(data):,} bytes.', '', '## Functions from .pdata', '']
    rva, size = directory(3)
    functions = []
    for p in range(offset(rva),offset(rva)+size,12):
        begin,end,_ = struct.unpack_from('<III',data,p)
        if begin and end > begin: functions.append((begin,end))
    # Union prevents chained/unwind aliases from double-counting coverage.
    covered = 0
    last = 0
    for begin,end in sorted(functions):
        covered += max(0,end-max(begin,last))
        last = max(last,end)
    text = next(s for s in sections if s['name']=='.text')
    out += [f'{len(functions)} runtime-function entries; union coverage {covered:,} / {text["raw"]:,} .text file bytes ({covered/text["raw"]:.2%}).',
            f'Residual {text["raw"]-covered:,} bytes: leaf functions without unwind entries, alignment, thunks and other uncovered code. Unwind ranges may be function fragments, not complete source functions.', '',
            '| Start RVA | Unwind range bytes | Map symbol(s) |', '|---|---:|---|']
    for begin,end in sorted(functions,key=lambda x:x[1]-x[0],reverse=True)[:50]:
        names = ' / '.join(n for n,_ in symbols.get(begin,[])) or '(no exact map symbol)'
        out.append(f'| {begin:08x} | {end-begin:,} | `{names.replace("|", "/")}` |')
    rd = next(s for s in sections if s['name']=='.rdata')
    points = sorted(r for r in symbols if rd['va'] <= r < rd['va']+rd['vs'])
    spans=[]
    for i,r in enumerate(points):
        end=points[i+1] if i+1<len(points) else rd['va']+rd['vs']
        spans.append((r,end-r,symbols[r]))
    out += ['', '## .rdata attribution', '',
            'Approximate address-to-next-symbol spans under LTCG folding. Aliases share one span; gaps, strings and anonymous constants may be charged to the preceding symbol. These are upper-bound attribution estimates, not source object sizes.', '',
            '| RVA | Approximate bytes | Symbols / object |', '|---|---:|---|']
    for r,n,names in sorted(spans,key=lambda x:x[1],reverse=True)[:50]:
        label=' / '.join(f'{name} [{obj}]' for name,obj in names).replace('|','/')
        out.append(f'| {r:08x} | {n:,} | `{label}` |')
    used=sum(n for _,n,_ in spans)
    out += ['',f'Attributed spans {used:,} + prefix/unmapped/section padding {rd["raw"]-used:,} = {rd["raw"]:,} .rdata file bytes.']
    for label, pattern in [('MixedWordsData',r'MIXED_WORDS'),('Vietnamese tables',r'Vietnamese\.obj')]:
        matches=[(n,names) for _,n,names in spans if any(re.search(pattern, name+' '+obj,re.I) for name,obj in names)]
        n=sum(n for n,_ in matches)
        out.append(f'{label}: approximate {n:,} bytes ({n/rd["raw"]:.2%} of .rdata); {len(matches)} distinct map spans. Dynamic map/vector storage is not .rdata.')
    out += ['', '## Resource census', '', '| Type / name / language | Payload bytes |', '|---|---:|']
    rr,rs = directory(2)
    start=offset(rr)
    entries=[]
    def resource_name(v):
        if not v & 0x80000000: return str(v)
        p=start+(v & 0x7fffffff)
        n=u16(p)
        return data[p+2:p+2+2*n].decode('utf-16le')
    def walk(rel,path):
        p=start+rel
        for i in range(u16(p+12)+u16(p+14)):
            key,value=struct.unpack_from('<II',data,p+16+8*i)
            names=path+[resource_name(key)]
            if value & 0x80000000: walk(value & 0x7fffffff,names)
            else:
                rv,n,_,_=struct.unpack_from('<IIII',data,start+value)
                entries.append((names,rv,n))
    walk(0,[])
    types={'3':'ICON','14':'GROUP_ICON','10':'RCDATA','24':'MANIFEST','16':'VERSION'}
    totals=collections.Counter()
    for names,rv,n in entries:
        label=types.get(names[0],names[0])
        if names[0]=='10': label = 'FONT' if names[1] in ('151','152') else 'RCDATA (certificate)' 
        totals[label]+=n
        out.append(f'| {label} / {" / ".join(names[1:])} | {n:,} |')
    rsrc=next(s for s in sections if s['name']=='.rsrc')
    # PE resource entries can alias payloads. Reconcile actual occupied ranges.
    ranges=sorted((rv,rv+n) for _,rv,n in entries)
    unique=0; last=0
    for a,b in ranges:
        unique+=max(0,b-max(a,last)); last=max(last,b)
    payload=sum(totals.values())
    out += ['', '; '.join(f'{k}: {v:,}' for k,v in sorted(totals.items()))+'.',
            f'Entry payload sum {payload:,} - alias overlap {payload-unique:,} + directory/string/alignment/section padding {rsrc["raw"]-unique:,} = {rsrc["raw"]:,} .rsrc bytes.', '', '## CRT pull verdicts', '',
            'Presence below is a map-symbol census; absence does not prove that all inlined code in the family is absent.', '']
    for label,pattern in [('locale',r'locale|_Locinfo|_Getgloballocale'),('iostream',r'iostream|basic_(?:i|o)stream|[?](?:cout|cin|cerr)@'),('stdio float formatting',r'format_float|fp_format|fltout|fptostr|cfltcvt')]:
        hits=sorted({n for ns in symbols.values() for n,_ in ns if re.search(pattern,n,re.I)})
        out.append(f'- {label}: {"PRESENT" if hits else "ABSENT"} ({len(hits)} matching symbols). '+ '; '.join(f'`{n}`' for n in hits[:8]))
    out += ['', '## Imports', '']
    ir,sz=directory(1)
    p=offset(ir)
    while any(struct.unpack_from('<IIIII',data,p)):
        oft,_,_,name,ft=struct.unpack_from('<IIIII',data,p)
        dll=cstr(offset(name)); names=[]
        q=offset(oft or ft)
        while True:
            thunk=struct.unpack_from('<Q',data,q)[0];q+=8
            if not thunk: break
            names.append(f'ordinal {thunk & 0xffff}' if thunk>>63 else cstr(offset(thunk)+2))
        out.append(f'- **{dll}**: '+', '.join(f'`{n}`' for n in names))
        p+=20
    return '\n'.join(out)+'\n'


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('exe',type=Path); ap.add_argument('map',type=Path)
    ap.add_argument('-o','--output',type=Path)
    args=ap.parse_args()
    result=report(args.exe,args.map)
    if args.output: args.output.write_text(result,encoding='utf-8')
    else: print(result,end='')

if __name__=='__main__': main()
