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
