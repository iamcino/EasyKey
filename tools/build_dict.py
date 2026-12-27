#!/usr/bin/env python3
"""Build the bundled word data (R-DICT-6, spec.md section 4).

    python3 tools/build_dict.py vi
    python3 tools/build_dict.py en <scowl dir>
    python3 tools/build_dict.py pairs <ek-pairs> [--check]

Outputs, in crates/easykey-engine/data/, are sorted by UTF-8 bytes so the
engine can search them in place:

- vi-syllables.txt  toneless syllables, generated from the rules below.
- en-words.txt      SCOWL words up to size 60 and names up to size 50, a-z
                    only, in lower case.
- en-vi-pairs.tsv   key sequences that are an English word and also give a
                    Vietnamese one, with the reading used when there is no
                    word before. Reviewed by hand: a rebuild keeps the
                    readings already in the file.

SCOWL input: Debian package scowl_2020.12.07-2_all.deb, sha256
e7982d627a52b45c254e41ebbb7c937321d232988f2c8264917cc7ae793aeba0,
directory usr/share/dict/scowl inside it. Its notice is SCOWL-COPYRIGHT.
No Vietnamese word list was used as input.
"""

import pathlib
import re
import subprocess
import sys

DATA = pathlib.Path(__file__).resolve().parent.parent / "crates/easykey-engine/data"

ONSETS = [""] + (
    "b c ch d đ g gh gi h k kh l m n ng ngh nh p ph qu r s t th tr v x".split()
)
RIMES = """
a ac ach ai am an ang anh ao ap at au ay
ăc ăm ăn ăng ăp ăt âc âm ân âng âp ât âu ây
e ec em en eng eo ep et ê êch êm ên ênh êp êt êu
i ia ich im in inh ip it iu iêc iêm iên iêng iêp iêt iêu
yêm yên yêng yêt yêu y
o oc oi om on ong op ot oa oac oach oai oam oan oang oanh oao oap oat oay
oăc oăm oăn oăng oăt oe oem oen oeo oet oong ooc
ô ôc ôi ôm ôn ông ôp ôt ơ ơi ơm ơn ơp ơt
u ua uc ui um un ung up ut uân uâng uât uây uê uêch uên uêt uênh uơ
uôc uôi uôm uôn uông uôt uy uya uych uyên uyêt uyn uynh uyp uyt uyu
ư ưa ưc ưi ưm ưng ưt ưu ươc ươi ươm ươn ương ươp ươt ươu
""".split()
# `qu` already holds the glide: only these rimes follow it.
QU_RIMES = """
a ac ach ai am an ang anh ao at au ay ăc ăm ăn ăng ăp ăt ân âng ât âu ây
e en eo et ê êch ên ênh êt êu i it ôc ơ ơi y ych yên yêt yn ynh yt
""".split()
# Real words outside the rules: place names and settled loans.
EXTRA = ["đăk", "lăk", "kông", "kan", "krông", "crôm"]


def write(name, lines):
    lines = sorted(set(lines), key=lambda s: s.encode())
    (DATA / name).write_bytes(("\n".join(lines) + "\n").encode())
    print(f"{name}: {len(lines)}")


def build_vi():
    out = set(EXTRA)
    for onset in ONSETS:
        for rime in QU_RIMES if onset == "qu" else RIMES:
            front = rime[0] in "eêiy"
            if onset in ("k", "gh", "ngh") and not front:
                continue
            if onset in ("c", "ng") and front:
                continue
            if onset == "g" and front and rime[0] != "i":
                continue
            if onset and rime.startswith("yê") and onset != "qu":
                continue
            if onset == "gi" and rime[0] == "i":
                rime = rime[1:]
            out.add(onset + rime)
    write("vi-syllables.txt", out)


# Names stop earlier: rare ones only add clashes with Vietnamese.
LIMITS = {"words": 60, "contractions": 60, "upper": 50, "proper-names": 50}


# Written in capitals or without the apostrophe, so SCOWL leaves them out here.
EXTRA_EN = "asap cors diff didnt doesnt thats usa wasnt".split()


def build_en(scowl):
    words = set(EXTRA_EN)
    for path in pathlib.Path(scowl).iterdir():
        m = re.fullmatch(r"(?:english|american|british)-([a-z-]+)\.(\d+)", path.name)
        if not m or int(m[2]) > LIMITS.get(m[1], 0):
            continue
        for word in path.read_text("latin-1").split():
            if re.fullmatch("[A-Z]?[a-z]+", word) and len(word) > 1:
                words.add(word.lower())
    write("en-words.txt", words)


def build_pairs(ek_pairs, check):
    """Ask the engine itself what each English word turns into."""
    path = DATA / "en-vi-pairs.tsv"
    reviewed = {}
    for line in path.read_text("utf-8").splitlines():
        keys, _, *choices = line.split("\t")
        reviewed[keys] = choices
    words = (DATA / "en-words.txt").read_text("utf-8")
    done = subprocess.run([ek_pairs], input=words, capture_output=True, text=True, check=True)
    lines = []
    for line in done.stdout.splitlines():
        keys, reading, kind = line.split("\t")
        # Not reviewed yet: a tone typed last is meant as a tone; one in
        # the middle of an English word is a letter.
        default = ["vi", "vi"] if kind == "tone-last" else ["en", "en"]
        lines.append("\t".join([keys, reading, *reviewed.get(keys, default)]))
    text = "".join(f"{line}\n" for line in lines)
    if check:
        sys.exit(0 if path.read_text("utf-8") == text else "en-vi-pairs.tsv is out of date")
    path.write_bytes(text.encode())
    print(f"en-vi-pairs.tsv: {len(lines)}")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["vi"]:
            build_vi()
        case ["en", scowl]:
            build_en(scowl)
        case ["pairs", ek_pairs, *rest]:
            build_pairs(ek_pairs, rest == ["--check"])
        case _:
            sys.exit(__doc__)
