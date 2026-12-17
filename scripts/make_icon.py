#!/usr/bin/env python3
"""Draws the BackPeek app icon (1024x1024). Usage: python3 scripts/make_icon.py icon.png && npx tauri icon icon.png
Requires: pip install cairocffi"""
import cairocffi as cairo, math, sys
S = 1024
out = sys.argv[1]
surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
c = cairo.Context(surf)

def squircle(cx, cy, r, n=5.0, steps=400):
    # macOS-style superellipse
    c.new_path()
    for i in range(steps + 1):
        t = 2 * math.pi * i / steps
        ct, st = math.cos(t), math.sin(t)
        x = cx + r * math.copysign(abs(ct) ** (2 / n), ct)
        y = cy + r * math.copysign(abs(st) ** (2 / n), st)
        c.line_to(x, y) if i else c.move_to(x, y)
    c.close_path()

def rrect(x, y, w, h, r):
    c.new_sub_path()
    c.arc(x + w - r, y + r, r, -math.pi / 2, 0); c.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    c.arc(x + r, y + h - r, r, math.pi / 2, math.pi); c.arc(x + r, y + r, r, math.pi, 1.5 * math.pi)
    c.close_path()

# --- background: deep indigo → violet, with soft top glow
R = 412
squircle(S / 2, S / 2 + 6, R)  # drop shadow
c.set_source_rgba(0, 0, 0, 0.28); c.fill()
squircle(S / 2, S / 2, R)
g = cairo.LinearGradient(0, 100, 0, 924)
g.add_color_stop_rgb(0, 0.33, 0.36, 0.98)
g.add_color_stop_rgb(1, 0.20, 0.12, 0.55)
c.set_source(g); c.fill_preserve()
c.save(); c.clip()
glow = cairo.RadialGradient(S * 0.5, S * 0.12, 0, S * 0.5, S * 0.12, S * 0.75)
glow.add_color_stop_rgba(0, 1, 1, 1, 0.28); glow.add_color_stop_rgba(1, 1, 1, 1, 0)
c.set_source(glow); c.paint()

# center the artwork
c.translate(-52, -38)
# --- photo stack (the backup)
def card(cx, cy, w, h, ang, fill, alpha=1.0):
    c.save(); c.translate(cx, cy); c.rotate(math.radians(ang))
    c.set_source_rgba(0.05, 0.03, 0.2, 0.30); rrect(-w/2 + 4, -h/2 + 18, w, h, 46); c.fill()
    c.set_source_rgba(*fill, alpha); rrect(-w/2, -h/2, w, h, 46); c.fill()
    c.restore()
card(470, 430, 420, 330, -12, (0.80, 0.82, 1.0), 0.55)
card(500, 455, 430, 340, -4, (0.90, 0.91, 1.0), 0.85)

# front photo with a landscape
cx, cy, w, h, ang = 520, 480, 440, 350, 5
c.save(); c.translate(cx, cy); c.rotate(math.radians(ang))
c.set_source_rgba(0.05, 0.03, 0.2, 0.35); rrect(-w/2 + 6, -h/2 + 22, w, h, 48); c.fill()
c.set_source_rgb(1, 1, 1); rrect(-w/2, -h/2, w, h, 48); c.fill()
ix, iy, iw, ih = -w/2 + 26, -h/2 + 26, w - 52, h - 52
rrect(ix, iy, iw, ih, 26); c.save(); c.clip()
sky = cairo.LinearGradient(0, iy, 0, iy + ih)
sky.add_color_stop_rgb(0, 1.0, 0.62, 0.45); sky.add_color_stop_rgb(0.55, 1.0, 0.82, 0.62); sky.add_color_stop_rgb(1, 1.0, 0.9, 0.75)
c.set_source(sky); c.paint()
c.set_source_rgb(1.0, 0.96, 0.82); c.arc(ix + iw * 0.70, iy + ih * 0.40, 44, 0, 2 * math.pi); c.fill()
def hill(points, col):
    c.move_to(ix - 20, iy + ih + 20)
    for p in points: c.line_to(ix + iw * p[0], iy + ih * p[1])
    c.line_to(ix + iw + 20, iy + ih + 20); c.close_path(); c.set_source_rgb(*col); c.fill()
hill([(0, 0.70), (0.28, 0.42), (0.50, 0.66), (0.72, 0.48), (1.0, 0.72)], (0.55, 0.40, 0.85))
hill([(0, 0.86), (0.35, 0.68), (0.62, 0.84), (1.0, 0.70)], (0.36, 0.24, 0.70))
c.restore(); c.restore()

# --- magnifier "peeking" into the backup
mx, my, mr = 640, 610, 150
# handle
c.save(); c.translate(mx, my); c.rotate(math.radians(45))
c.set_source_rgba(0.05, 0.03, 0.2, 0.35); rrect(mr - 6, -34 + 14, 210, 68, 34); c.fill()
hg = cairo.LinearGradient(0, -34, 0, 34); hg.add_color_stop_rgb(0, 1, 1, 1); hg.add_color_stop_rgb(1, 0.82, 0.84, 0.95)
c.set_source(hg); rrect(mr - 10, -34, 210, 68, 34); c.fill()
c.restore()
# lens shadow
c.set_source_rgba(0.05, 0.03, 0.2, 0.35); c.arc(mx + 6, my + 20, mr + 30, 0, 2 * math.pi); c.fill()
# glass: magnified view of the landscape
c.save(); c.arc(mx, my, mr, 0, 2 * math.pi); c.clip()
lg = cairo.LinearGradient(0, my - mr, 0, my + mr)
lg.add_color_stop_rgb(0, 1.0, 0.70, 0.52); lg.add_color_stop_rgb(1, 1.0, 0.88, 0.70)
c.set_source(lg); c.paint()
c.set_source_rgb(1.0, 0.97, 0.85); c.arc(mx + 30, my - 30, 58, 0, 2 * math.pi); c.fill()
c.move_to(mx - mr - 10, my + mr + 10); c.line_to(mx - mr, my + 30); c.line_to(mx - 40, my - 20); c.line_to(mx + 50, my + 60)
c.line_to(mx + mr, my + 10); c.line_to(mx + mr + 10, my + mr + 10); c.close_path(); c.set_source_rgb(0.55, 0.40, 0.85); c.fill()
c.move_to(mx - mr - 10, my + mr + 10); c.line_to(mx - mr, my + 90); c.line_to(mx - 10, my + 70); c.line_to(mx + mr, my + 110)
c.line_to(mx + mr + 10, my + mr + 10); c.close_path(); c.set_source_rgb(0.36, 0.24, 0.70); c.fill()
# glass highlight
hl = cairo.LinearGradient(mx - mr, my - mr, mx, my)
hl.add_color_stop_rgba(0, 1, 1, 1, 0.55); hl.add_color_stop_rgba(1, 1, 1, 1, 0)
c.set_source(hl); c.arc(mx - 40, my - 50, mr * 0.75, 0, 2 * math.pi); c.fill()
c.restore()
# ring
c.set_line_width(34); rg = cairo.LinearGradient(mx - mr, my - mr, mx + mr, my + mr)
rg.add_color_stop_rgb(0, 1, 1, 1); rg.add_color_stop_rgb(1, 0.80, 0.82, 0.95)
c.set_source(rg); c.arc(mx, my, mr + 4, 0, 2 * math.pi); c.stroke()
c.restore()

# subtle inner border on the squircle
squircle(S / 2, S / 2, R - 1); c.set_line_width(2); c.set_source_rgba(1, 1, 1, 0.12); c.stroke()
surf.write_to_png(out)
