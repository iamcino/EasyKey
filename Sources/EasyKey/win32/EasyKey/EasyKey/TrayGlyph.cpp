/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only OR MIT

This file was written for EasyKey and holds no OpenKey code.
Inside EasyKey it is used under the GNU GPL version 3, like
the rest of the program. On its own you may also use it under
the MIT license, see LICENSES/MIT.txt.
-----------------------------------------------------------*/
#include "TrayGlyph.h"
#include <cmath>

#define SAMPLES 8 //per pixel side, for the edges that cannot sit on the grid

struct Point { float x, y; };

//the squircle of the app icon (a superellipse, |x|^5 + |y|^5 <= 1), so its corners bend smoothly into the sides
static bool insideSquircle(const float& x, const float& y, const float& left, const float& top, const float& side) {
	float half = side / 2;
	float dx = fabsf(x - left - half) / half, dy = fabsf(y - top - half) / half;
	if (dx > 1 || dy > 1)
		return false;
	return dx * dx * dx * dx * dx + dy * dy * dy * dy * dy <= 1;
}

//distance from (x, y) to the segment a-b, squared
static float distanceToSegment2(const float& x, const float& y, const Point& a, const Point& b) {
	float dx = b.x - a.x, dy = b.y - a.y;
	float t = ((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy);
	t = t < 0 ? 0 : t > 1 ? 1 : t;
	float px = a.x + t * dx - x, py = a.y + t * dy - y;
	return px * px + py * py;
}

//E: a stem and three arms on whole pixels, from left at the rows top to top + height
static bool insideE(const float& x, const float& y, const int& left, const int& top, const int& height,
					const int& width, const int& stroke) {
	int bottom = top + height;
	int middle = top + (height - stroke) / 2;
	int middleRight = left + width - (stroke + 1) / 2;
	return (x >= left && x < left + stroke && y >= top && y < bottom) ||
		(x >= left && x < left + width && ((y >= top && y < top + stroke) || (y >= bottom - stroke && y < bottom))) ||
		(x >= left && x < middleRight && y >= middle && y < middle + stroke);
}

//mixed mode: where E sits on the English half, left, top, cap height, width and stroke, all whole pixels.
//The sizes the taskbar uses most are set by hand; the rest are worked out from the tile
struct MixedE { int left, top, height, width, stroke; };

static MixedE mixedE(const int& size, const int& inset, const int& side) {
	switch (size) {
	case 16: return { 3, 3, 5, 4, 1 };
	case 20: return { 4, 3, 7, 4, 1 };
	case 24: return { 4, 3, 10, 5, 2 };
	}
	MixedE e;
	e.stroke = (int)floorf(side * 0.075f + 0.5f);
	if (e.stroke < 1)
		e.stroke = 1;
	e.left = e.top = inset + (int)floorf(side * 0.11f + 0.5f);
	e.height = (int)floorf(side * 0.43f + 0.5f);
	if ((e.height - e.stroke) % 2)
		e.height++;
	e.width = (int)floorf(e.height * 0.58f + 0.5f);
	//the whole E stays on its side of the diagonal, a pixel clear of it
	while (e.left + e.top + e.width + e.height > size - 1 && e.height > 3 * e.stroke + 2) {
		e.height -= 2;
		e.width = (int)floorf(e.height * 0.58f + 0.5f);
	}
	return e;
}

void drawTrayGlyph(const int& size, const int& letters,
				   std::vector<unsigned char>& tile, std::vector<unsigned char>& letter,
				   std::vector<unsigned char>& english, std::vector<unsigned char>& englishLetter,
				   int& tileTop, int& tileBottom) {
	tile.assign((size_t)size * size, 0);
	letter.assign((size_t)size * size, 0);
	english.assign((size_t)size * size, 0);
	englishLetter.assign((size_t)size * size, 0);
	tileTop = tileBottom = 0;
	if (size <= 0)
		return;

	//the squircle tile of the app icon. It fills the icon at 16 and 20 px, where every pixel counts,
	//and keeps a thin margin above that
	int inset = size < 20 ? 0 : (size + 8) / 24;
	int side = size - 2 * inset;
	int capHeight = side;
	tileTop = inset;
	tileBottom = inset + side;
	bool mixed = letters == TRAY_GLYPH_EV;

	int height, stroke, top, eWidth, eLeft;
	float vHeight, vStroke, vWidth, vTop, vCenter;
	if (mixed) {
		//the tile is cut on the diagonal through its middle: English above it, E in the accent color,
		//Vietnamese below it, V in white. The two letters are the same height and mirror each other's place
		MixedE e = mixedE(size, inset, side);
		eLeft = e.left;
		top = e.top;
		height = e.height;
		eWidth = e.width;
		stroke = e.stroke;
		vHeight = (float)height;
		vStroke = side * 0.105f < 1.6f ? 1.6f : side * 0.105f;
		vWidth = size - e.left - e.top - height + vStroke * 0.25f - 0.1f;
		if (vWidth > vHeight)
			vWidth = vHeight;
		vTop = (float)(size - e.top - height);
		vCenter = size - e.left - vWidth / 2;
	} else {
		//E: three bars and two gaps of about one stroke each, and its middle bar has to land on whole pixels too
		height = (int)floorf(capHeight * 0.5f + 0.5f);
		stroke = (int)floorf(height / 5.0f + 0.5f);
		if (stroke < 1)
			stroke = 1;
		else if (stroke < 2 && height >= 7)
			stroke = 2;
		if ((height - stroke) % 2)
			height++;
		top = tileTop + (capHeight - height) / 2;
		eWidth = (int)floorf(height * 0.7f + 0.5f);
		eLeft = inset + (side - eWidth + 1) / 2; //half a pixel right: the stem makes E heavy on the left

		//V: two strokes with round ends meeting at the foot, like the app icon, as wide as it is tall
		vHeight = capHeight * 0.54f;
		vStroke = capHeight * 0.15f;
		if (vStroke < 1.6f)
			vStroke = 1.6f;
		vWidth = vHeight;
		vTop = tileTop + (capHeight - vHeight) / 2.0f;
		vCenter = inset + side / 2.0f;
	}
	Point vLeft = { vCenter - vWidth / 2 + vStroke / 2, vTop + vStroke / 2 };
	Point vRight = { vCenter + vWidth / 2 - vStroke / 2, vTop + vStroke / 2 };
	Point vFoot = { vCenter, vTop + vHeight - vStroke / 2 };
	float reach = vStroke * vStroke / 4;
	bool drawE = letters != TRAY_GLYPH_V, drawV = letters != TRAY_GLYPH_E;

	for (int py = 0; py < size; py++) {
		for (int px = 0; px < size; px++) {
			int inTile = 0, inLetter = 0, inEnglish = 0, inEnglishLetter = 0;
			for (int sy = 0; sy < SAMPLES; sy++) {
				for (int sx = 0; sx < SAMPLES; sx++) {
					float x = px + (sx + 0.5f) / SAMPLES, y = py + (sy + 0.5f) / SAMPLES;
					if (!insideSquircle(x, y, (float)inset, (float)tileTop, (float)side))
						continue;
					inTile++;
					bool onV = drawV && (distanceToSegment2(x, y, vLeft, vFoot) <= reach || distanceToSegment2(x, y, vRight, vFoot) <= reach);
					bool onE = drawE && insideE(x, y, eLeft, top, height, eWidth, stroke);
					if (mixed && x + y < size) { //the English half
						if (onE)
							inEnglishLetter++;
						else
							inEnglish++;
					} else if (mixed) {
						inLetter += onV ? 1 : 0;
					} else {
						inLetter += onV || onE ? 1 : 0;
					}
				}
			}
			tile[py * size + px] = (unsigned char)(inTile * 255 / (SAMPLES * SAMPLES));
			letter[py * size + px] = (unsigned char)(inLetter * 255 / (SAMPLES * SAMPLES));
			english[py * size + px] = (unsigned char)(inEnglish * 255 / (SAMPLES * SAMPLES));
			englishLetter[py * size + px] = (unsigned char)(inEnglishLetter * 255 / (SAMPLES * SAMPLES));
		}
	}
}

//0..1 channels of a 0xRRGGBB color
struct Rgb { float r, g, b; };

static Rgb toRgb(const uint32_t& c) {
	return { ((c >> 16) & 0xFF) / 255.0f, ((c >> 8) & 0xFF) / 255.0f, (c & 0xFF) / 255.0f };
}

static Rgb mixRgb(const Rgb& a, const Rgb& b, const float& t) {
	return { a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t };
}

void shadeTrayGlass(const int& size, const int& letters, const TrayGlyphColors& colors, const bool& darkTaskbar,
					std::vector<uint32_t>& pixels) {
	std::vector<unsigned char> tile, letter, english, englishLetter;
	int tileTop, tileBottom;
	drawTrayGlyph(size, letters, tile, letter, english, englishLetter, tileTop, tileBottom);
	pixels.assign((size_t)size * size, 0);
	if (size <= 0)
		return;

	//how see-through the tile is: 86%, the cards of the Glass windows. Thinner, the taskbar washes
	//a deep tile out under its white letter on a light taskbar and greys a white one on a dark taskbar
	const float body = 0.86f;
	//the light edge stays softer on a light taskbar, where a bright rim melts into it
	const float rimStart = darkTaskbar ? 0.62f : 0.48f, rimEnd = darkTaskbar ? 0.14f : 0.08f;
	const Rgb white = { 1, 1, 1 }, black = { 0, 0, 0 };
	//the pane is mixed so that over a plain taskbar of Windows 11 (about #F3F3F3 light, #202020 dark) it
	//comes out in the very color of the solid tile, the accent of the windows, and its letter keeps the
	//contrast it has there; only a wallpaper tinting the taskbar shows through, as on glass
	const Rgb taskbar = darkTaskbar ? Rgb{ 0x20 / 255.0f, 0x20 / 255.0f, 0x20 / 255.0f } : Rgb{ 0xF3 / 255.0f, 0xF3 / 255.0f, 0xF3 / 255.0f };
	auto behind = [&](const Rgb& c) {
		auto one = [&](const float& v, const float& under) {
			float x = (v - (1 - body) * under) / body;
			return x < 0 ? 0 : x > 1 ? 1 : x;
		};
		return Rgb{ one(c.r, taskbar.r), one(c.g, taskbar.g), one(c.b, taskbar.b) };
	};
	const Rgb tileColor = behind(toRgb(colors.tile)), letterColor = toRgb(colors.letter);
	const Rgb englishColor = behind(toRgb(colors.english)), englishLetterColor = toRgb(colors.englishLetter);
	float span = tileBottom > tileTop + 1 ? (float)(tileBottom - tileTop - 1) : 1.0f;

	//the pane: lighter and shining only above the letters, from the top to lightEnd of the tile,
	//so a white letter keeps the contrast it has on the solid tile; a shade deeper toward the foot
	const float lightTop = 0.22f, lightEnd = 0.16f, shineStrength = 0.24f, shineEnd = 0.16f, deepFoot = 0.14f;

	auto at = [&](const std::vector<unsigned char>& v, const int& x, const int& y) {
		return x < 0 || y < 0 || x >= size || y >= size ? 0 : (int)v[y * size + x];
	};
	for (int y = 0; y < size; y++) {
		for (int x = 0; x < size; x++) {
			int i = y * size + x;
			int t = tile[i];
			if (t == 0)
				continue;
			int l = letter[i], en = english[i], el = englishLetter[i];
			int plain = t - l - en - el;
			if (plain < 0)
				plain = 0;
			int parts = plain + l + en + el;
			if (parts == 0)
				continue;

			//glass body: lighter at the top, a shade deeper at the foot, like a pane lit from above
			float down = (y - tileTop) / span;
			down = down < 0 ? 0 : down > 1 ? 1 : down;
			auto pane = [&](const Rgb& base) {
				Rgb c = down < lightEnd ? mixRgb(base, white, lightTop * (1 - down / lightEnd))
					: down > 0.5f ? mixRgb(base, black, deepFoot * (down * 2 - 1)) : base;
				//the shine across the top
				if (down < shineEnd) {
					float shine = 1 - down / shineEnd;
					c = mixRgb(c, white, shineStrength * shine * shine);
				}
				//the light edge: the outermost pixels of the tile, brightest at the top left
				bool edge = t < 255 || at(tile, x - 1, y) < 255 || at(tile, x + 1, y) < 255 ||
					at(tile, x, y - 1) < 255 || at(tile, x, y + 1) < 255;
				if (edge) {
					float d = (x + y) / (2.0f * (size - 1));
					c = mixRgb(c, white, rimStart + (rimEnd - rimStart) * d);
				}
				return c;
			};
			Rgb plainColor = pane(tileColor), englishPane = pane(englishColor);

			//the parts by how much of the pixel each covers; the letters are solid, the panes see-through
			float wPlain = plain * body, wEnglish = en * body, wLetter = (float)l, wEnglishLetter = (float)el;
			float weight = wPlain + wEnglish + wLetter + wEnglishLetter;
			Rgb c = {
				(plainColor.r * wPlain + englishPane.r * wEnglish + letterColor.r * wLetter + englishLetterColor.r * wEnglishLetter) / weight,
				(plainColor.g * wPlain + englishPane.g * wEnglish + letterColor.g * wLetter + englishLetterColor.g * wEnglishLetter) / weight,
				(plainColor.b * wPlain + englishPane.b * wEnglish + letterColor.b * wLetter + englishLetterColor.b * wEnglishLetter) / weight };
			float alpha = t / 255.0f * weight / parts;
			auto byte = [](const float& v) { return (uint32_t)(v < 0 ? 0 : v > 1 ? 255 : v * 255 + 0.5f); };
			pixels[i] = (byte(alpha) << 24) | (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b);
		}
	}
}
