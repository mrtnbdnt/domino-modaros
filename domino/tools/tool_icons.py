"""Draws the buttons of the function column into assets/icons.txt: python tools/tool_icons.py

The format is the one of Modaros (see modaros/src/glyph.rs). Large buttons are 64 x 52, small ones 40 x 36.
Each shows the cloth with pieces on it and one thing that happens to them.
"""
import math, pathlib

INK = '#141820'
CLOTH = ('#f7fafd', '#c4d6e4')
SKIN = ('#ffd09a', '#ef9a4c')      # pieces
SEA = ('#8be6d6', '#2ba898')       # pieces that are being worked on
RED = ('#ff7a6b', '#d3302c')
SUN = ('#ffe873', '#f2b01e')
SKY = ('#9fd8ff', '#3f8fe0')
STEEL = ('#ffffff', '#aeb8c4')


def bez(a, b, c, d, n=9):
    return [tuple((1-t)**3*p + 3*(1-t)**2*t*q + 3*(1-t)*t*t*r + t**3*s for p, q, r, s in zip(a, b, c, d)) for t in (i/n for i in range(n+1))]


def way(start, *steps):
    p = [start]
    for s in steps:
        p += bez(p[-1], *s)[1:] if isinstance(s[0], tuple) else [s]
    return p


def ring(x, y, r, a=0, b=360, n=26, ry=None):
    ry = ry or r
    return [(x + r*math.cos(math.radians(a+(b-a)*i/n)), y + ry*math.sin(math.radians(a+(b-a)*i/n))) for i in range(n + (b-a != 360))]


def turn(p, deg, at):
    s, c = math.sin(math.radians(deg)), math.cos(math.radians(deg))
    return [(at[0]+(x-at[0])*c-(y-at[1])*s, at[1]+(x-at[0])*s+(y-at[1])*c) for x, y in p]


# Pieces in a box of 1 x 1, hem on the left.
BODICE = way((0, 1), (0, 0), (.58, 0), ((.62, .22), (.72, .3), (.86, .24)), (1, .42), ((.88, .56), (.84, .74), (.86, 1)))
SLEEVE = way((0, .1), (.5, 0), ((.72, .02), (.9, .22), (1, .5)), ((.9, .78), (.72, .98), (.5, 1)), (0, .9))
COLLAR = way((0, 1), (.1, .12), ((.35, .34), (.65, .34), (.9, .12)), (1, 1), ((.7, .78), (.3, .78), (0, 1)))
BAND = [(0, 0), (1, 0), (1, 1), (0, 1)]


def fit(shape, x, y, w, h):
    return [(x+a*w, y+b*h) for a, b in shape]


def fmt(p):
    o = []
    for x, y in p:
        q = f'{round(x, 1):g},{round(y, 1):g}'
        if not o or o[-1] != q:
            o.append(q)
    return ' '.join(o)


class Icon:
    def __init__(s, name, small=False):
        s.name, s.small, s.ops = name, small, []

    def line(s, c, w, p, close=False):
        s.ops.append(f'b {c} {w} {fmt(p + p[:2] if close else p)}')

    def fill(s, c, p, edge=INK, w=1.3):
        if p[0] == p[-1]:
            p = p[:-1]
        s.ops.append(f'G {c[0]} {c[1]} {fmt(p)}')
        if edge:
            s.line(edge, w, p, True)

    def shade(s, p, dx=1.2, dy=1.6):
        s.ops.append(f'f #00000038 {fmt([(x+dx, y+dy) for x, y in (p[:-1] if p[0] == p[-1] else p)])}')

    def piece(s, shape, x, y, w, h, c=SKIN):
        p = fit(shape, x, y, w, h)
        s.shade(p, .9, 1.2)
        s.fill(c, p, INK, 1.1)

    def cloth(s, x, y, w, h):
        p = fit(BAND, x, y, w, h)
        s.shade(p, 1.5, 2)
        s.fill(CLOTH, p, INK, 1.3)

    def arrow(s, a, b, c=RED, t=3.4, head=8.5):
        d = math.dist(a, b)
        u = ((b[0]-a[0])/d, (b[1]-a[1])/d)
        n = (-u[1], u[0])
        k = (b[0]-u[0]*head, b[1]-u[1]*head)
        q = lambda o, v: (o[0]+n[0]*v, o[1]+n[1]*v)
        p = [q(a, t), q(k, t), q(k, head*.88), b, q(k, -head*.88), q(k, -t), q(a, -t)]
        s.shade(p)
        s.fill(c, p, INK, 1.2)

    def around(s, x, y, r, a, b, c=RED, t=3.2, head=8.5):
        """A bent arrow from angle a to b."""
        end = math.radians(b)
        d = 1 if b > a else -1
        tip = (x+r*math.cos(end) - d*math.sin(end)*head, y+r*math.sin(end) + d*math.cos(end)*head)
        p = ring(x, y, r+t, a, b, 16) + [(x+(r+head*.88)*math.cos(end), y+(r+head*.88)*math.sin(end)), tip, (x+(r-head*.88)*math.cos(end), y+(r-head*.88)*math.sin(end))] + ring(x, y, r-t, b, a, 16)
        s.shade(p)
        s.fill(c, p, INK, 1.2)

    def bar(s, a, b, c, w=3):
        s.line(INK, w+2.4, [a, b])
        s.line(c, w, [a, b])

    def glass(s, x, y, r, sign=None):
        k = .7071
        s.line(INK, r*.62, [(x+r*k, y+r*k), (x+r*1.95*k, y+r*1.95*k)])
        s.line('#e98a2e', r*.36, [(x+r*1.1*k, y+r*1.1*k), (x+r*1.88*k, y+r*1.88*k)])
        s.fill(STEEL, ring(x, y, r))
        s.fill(('#d8f1ff', '#79c3f2'), ring(x, y, r*.76), INK, 1)
        s.line('#ffffffd0', max(1.2, r*.12), ring(x, y, r*.52, 195, 260, 6))
        if sign:
            v = r*.42
            s.line(INK, r*.24, [(x-v, y), (x+v, y)])
            if sign == '+':
                s.line(INK, r*.24, [(x, y-v), (x, y+v)])

    def shaking(s, x, y, h, side):
        for i in range(2):
            o = x + side*i*3.4
            s.line('#ffffff', 1.5, ring(o - side*h*.55, y, h*(.62+.1*i), 150 if side < 0 else -30, 210 if side < 0 else 30, 7))

    def out(s):
        return f"{s.name} {'40x36' if s.small else '64x52'}: " + ' ; '.join(s.ops)


def packed(i, x, y, w, h, c=SKIN, c2=None):
    """A piece of cloth with pieces laid close together."""
    i.cloth(x, y, w, h)
    m, g = w*.045, w*.035
    a, b = (w-2*m-g)*.52, (w-2*m-g)*.48
    t = (h-2*m-g)/2
    i.piece(BODICE, x+m, y+m, a, t, c)
    i.piece(SLEEVE, x+m, y+m+t+g, b, t, c2 or c)
    i.piece(SLEEVE, x+m+a+g, y+m, b, t, c2 or c)
    i.piece(BODICE, x+m+b+g, y+m+t+g, a, t, c)


def scissors(i, x, y, k=1.0, deg=0):
    at = (x, y)
    q = lambda p: turn([(x+a*k, y+b*k) for a, b in p], deg, at)
    for f in (1, -1):
        i.fill(STEEL, q([(2, -1.6*f), (-19, 2.6*f), (-21, 4.4*f), (-17, 5.0*f), (3, 2*f)]), INK, 1.1)
    for f in (1, -1):
        i.line(INK, 5.2*k, q([(1, 0), (7, 4.2*f)]))
        i.line('#e23a36', 3*k, q([(2, .6*f), (7, 4.2*f)]))
        i.line(INK, 5*k, q(ring(12, 6*f, 4.6)), True)
        i.line('#e23a36', 2.7*k, q(ring(12, 6*f, 4.6)), True)
    i.ops.append(f'O {INK} {x+.4*k:.1f},{y:.1f} {1.3*k:.1f}')


def gear(i, x, y, r, c):
    p = []
    for n in range(8):
        for a, f in ((-15, 1), (-9, 1.28), (9, 1.28), (15, 1)):
            t = math.radians(n*45+a)
            p.append((x+r*f*math.cos(t), y+r*f*math.sin(t)))
    i.shade(p)
    i.fill(c, p, INK, 1.2)
    i.fill(CLOTH, ring(x, y, r*.42), INK, 1.1)


def link(i, x, y, w, h, deg):
    p = ring(x-w/2+h/2, y, h/2, 90, 270, 10) + ring(x+w/2-h/2, y, h/2, -90, 90, 10)
    p = turn(p, deg, (x, y))
    i.line(INK, 5.6, p, True)
    i.line('#4f8df0', 3.2, p, True)


L = []


def icon(name, small=False):
    i = Icon(name, small)
    L.append(i)
    return i


i = icon('reject_group')
i.cloth(3, 28, 58, 20)
i.piece(SLEEVE, 6, 31, 15, 14)
i.piece(BAND, 45, 31, 13, 14)
i.piece(BODICE, 22, 5, 22, 17, SEA)
i.line('#5b7488', 1, fit(BODICE, 23, 31, 20, 14), True)
i.arrow((52, 26), (52, 4))
i.arrow((12, 26), (12, 4))

i = icon('restore_saved')
packed(i, 4, 20, 40, 29)
i.around(31, 25, 18, -165, 8)
i.fill(SKY, [(42, 30), (58, 30), (61, 33), (61, 49), (42, 49)])
i.fill(STEEL, [(46, 30), (56, 30), (56, 36.5), (46, 36.5)], INK, .9)
i.fill(CLOTH, [(45.5, 40.5), (57.5, 40.5), (57.5, 49), (45.5, 49)], INK, .9)

i = icon('lowering')
i.cloth(3, 4, 58, 44)
i.piece(BODICE, 6, 7, 21, 17)
i.piece(SLEEVE, 6, 28, 19, 17)
i.line('#5b7488', 1, fit(SLEEVE, 29, 8, 16, 15), True)
i.piece(SLEEVE, 42, 8, 16, 15, SEA)
i.arrow((56, 35), (30, 35))

i = icon('fuse')
i.piece(BODICE, 11, 11, 42, 30)
q = fit(BAND, 4, 5, 56, 42)
i.line(INK, 4.2, q, True)
i.line('#ffd53d', 2.2, q, True)
for x, y in q:
    i.fill(SUN, ring(x, y, 3.2, n=12), INK, 1)

i = icon('marriage')
i.piece(BODICE, 3, 5, 27, 23)
i.piece(SLEEVE, 34, 24, 27, 23, SEA)
link(i, 27.5, 24, 17, 10, 38)
link(i, 37.5, 31.5, 17, 10, 38)

i = icon('cut_piece')
i.piece(BODICE, 4, 4, 48, 19)
i.piece([(0, 0), (.86, 0), (.9, 1), (0, 1)], 4, 29, 48, 18)
i.line('#ffffff', 1.4, [(1, 26), (12, 26)])
scissors(i, 40, 26, 1.12)

i = icon('zoom')
packed(i, 3, 5, 44, 34)
i.glass(37, 24, 15)

i = icon('overlaps')
a, b = fit(BODICE, 4, 5, 36, 27), fit(BAND, 25, 19, 35, 28)
i.shade(a)
i.fill(SKIN, a)
i.shade(b)
i.fill(SEA, b)
i.fill(RED, [(25, 19), (38.2, 19), (35.6, 25), (35, 32), (25, 32)])
i.line('#ffffff', 2.4, [(30.4, 21.6), (30.4, 26.4)])
i.ops.append('O #ffffff 30.4,29.4 1.3')

i = icon('bar_v', True)
packed(i, 2, 5, 36, 26)
i.bar((20, 1), (20, 35), '#4aa3ff', 3)

i = icon('bar_h', True)
packed(i, 2, 5, 36, 26)
i.bar((0, 18), (40, 18), '#4aa3ff', 3)

i = icon('end_bar', True)
i.cloth(2, 6, 36, 25)
i.piece(BODICE, 4, 8, 17, 10)
i.piece(SLEEVE, 4, 20, 14, 9)
i.bar((25, 34), (25, 2), '#ffd53d', 3)
i.fill(RED, [(26.5, 2), (37, 5.6), (26.5, 9.4)], INK, 1)

i = icon('zoom_in', True)
i.glass(16, 14.5, 12, '+')

i = icon('whole', True)
i.cloth(8, 9, 24, 18)
i.piece(BODICE, 11, 12, 18, 12)
for x, y, u, v in ((1.5, 2, 1, 1), (38.5, 2, -1, 1), (1.5, 34, 1, -1), (38.5, 34, -1, -1)):
    p = [(x+8.5*u, y), (x, y), (x, y+8.5*v)]
    i.line(INK, 5, p)
    i.line('#ffd53d', 2.6, p)

i = icon('zoom_out', True)
i.glass(16, 14.5, 12, '-')

i = icon('slice_v')
for x, w, c in ((2, 19, SKIN), (43, 19, SEA)):
    i.cloth(x, 4, w, 44)
    i.piece(BODICE, x+2.5, 7, w-5, 18, c)
    i.piece(SLEEVE, x+2.5, 28, w-5, 17, c)
i.arrow((31, 26), (42.5, 26), RED, 2.6, 7)
i.arrow((33, 26), (21.5, 26), RED, 2.6, 7)

i = icon('slice_h')
for y, c in ((2, SKIN), (34, SEA)):
    i.cloth(4, y, 56, 16)
    i.piece(BODICE, 7, y+2.2, 24, 11.6, c)
    i.piece(SLEEVE, 34, y+2.2, 23, 11.6, c)
i.arrow((32, 26), (32, 34), RED, 2.6, 6)
i.arrow((32, 26), (32, 18), RED, 2.6, 6)

i = icon('finish')
packed(i, 3, 5, 58, 42)
p = [(37, 1), (17, 28), (29, 28), (24, 51), (47, 21), (34.5, 21), (42, 1)]
i.shade(p, 1.8, 2)
i.fill(SUN, p, INK, 1.6)

i = icon('optimize')
packed(i, 3, 5, 44, 34)
gear(i, 44, 32, 12, SKY)
gear(i, 26, 40, 7.4, STEEL)

for name, c, c2 in (('shake_all', SEA, SEA), ('shake_zone', SKIN, SKIN), ('shake_selected', SKIN, SKIN)):
    i = icon(name, True)
    i.cloth(2, 4, 22, 28)
    if name == 'shake_zone':
        i.fill(('#fff3a8', '#ffd84f'), fit(BAND, 12.5, 4, 11.5, 28), INK, 1)
    i.piece(BODICE, 4, 6.5, 17.5, 10, c)
    i.piece(SLEEVE, 4, 19.5, 16.5, 10, SUN if name == 'shake_selected' else c2)
    i.arrow((39, 11.5), (26, 11.5), RED, 2, 6)
    i.arrow((39, 24.5), (26, 24.5), RED, 2, 6)

for name, deg in (('up', 0), ('right', 90), ('down', 180), ('left', 270)):
    i = icon(name, True)
    p = turn([(20, 6), (32, 20), (25, 20), (25, 30), (15, 30), (15, 20), (8, 20)], deg, (20, 18))
    i.shade(p)
    i.fill(('#ffffff', '#b9cbdc'), p, INK, 1.4)

out = pathlib.Path(__file__).parent.parent / 'assets' / 'icons.txt'
out.parent.mkdir(exist_ok=True)
out.write_text('# Buttons of the function column. Made by tools/tool_icons.py; change that and run it again.\n' + '\n'.join(i.out() for i in L) + '\n', encoding='utf-8', newline='\n')
print(len(L), 'icons')
