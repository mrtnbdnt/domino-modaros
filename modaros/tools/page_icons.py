"""Draws the nine page buttons and puts them in assets/icons.txt: python tools/page_icons.py

Everything on a board is drawn flat, 100 x 60, and then tilted, so all boards are seen from the same side.
"""
import math, pathlib

INK = '#141820'

# ---- flat shapes ----
def bez(a, b, c, d, n=10):
    return [tuple((1-t)**3*p + 3*(1-t)**2*t*q + 3*(1-t)*t*t*r + t**3*s for p, q, r, s in zip(a, b, c, d)) for t in (i/n for i in range(n+1))]

def way(start, *steps):
    """Straight steps are (x,y); curves are ((x,y),(x,y),(x,y))."""
    p = [start]
    for s in steps:
        p += bez(p[-1], *s)[1:] if isinstance(s[0], tuple) else [s]
    return p

def closed(p):
    return p + [p[0]]

def ring(cx, cy, rx, ry=None, a=0, b=360, n=28):
    ry = rx if ry is None else ry
    return [(cx + rx*math.cos(math.radians(a+(b-a)*i/n)), cy + ry*math.sin(math.radians(a+(b-a)*i/n))) for i in range(n + (0 if b-a == 360 else 1))]

def move(p, dx=0, dy=0, k=1.0, turn=0.0, at=(0, 0)):
    s, c = math.sin(math.radians(turn)), math.cos(math.radians(turn))
    return [(at[0]+dx+((x-at[0])*c-(y-at[1])*s)*k, at[1]+dy+((x-at[0])*s+(y-at[1])*c)*k) for x, y in p]

# ---- the board: flat 100 x 60, seen from the front right ----
def tilt(p):
    out = []
    for x, y in p:
        s, t = x/100, y/60
        out.append((9 + 97*s + 31*t + 5*s*t, 17 + 38*t))
    return out

def fmt(p):
    o = []
    for x, y in p:
        q = f'{x:.1f},{y:.1f}'.replace('.0,', ',')
        q = q[:-2] if q.endswith('.0') else q
        if not o or o[-1] != q:
            o.append(q)
    return ' '.join(o)

class Icon:
    def __init__(s, name): s.name, s.ops = name, []
    def fill(s, c, p, edge=None, w=1.0):
        p = p[:-1] if p[0] == p[-1] else p
        c = c if isinstance(c, tuple) else (c, c)
        s.ops.append(f'G {c[0]} {c[1]} {fmt(p)}')
        if edge: s.line(edge, w, closed(p))
    def line(s, c, w, p): s.ops.append(f'b {c} {w} {fmt(p)}')
    def dash(s, c, p): s.ops.append(f'd {c} {fmt(p)}')
    def text(s, c, x, y, size, t): s.ops.append(f't {c} {x},{y} {size} {t}')
    def dot(s, c, x, y, r): s.ops.append(f'O {c} {x:.1f},{y:.1f} {r}')
    def out(s): return f'{s.name} 150x72: ' + ' ; '.join(s.ops)
    # On the board.
    def board(s, light, dark):
        a, b, c, d = tilt([(0, 0), (100, 0), (100, 60), (0, 60)])
        down = lambda p, h: (p[0], p[1]+h)
        s.fill('#0000002c', [(a[0]+4, a[1]+9), (b[0]+7, b[1]+9), (c[0]+6, c[1]+10), (d[0]+5, d[1]+10)])
        s.fill('#c3c9d2', [a, d, down(d, 5), down(a, 5)], INK)
        s.fill('#eef1f5', [d, c, down(c, 5), down(d, 5)], INK)
        s.fill((light, dark), [a, b, c, d], INK, 1.2)
    def flat(s, c, p, edge=INK, w=1.1, lift=0):
        q = [(x, y-lift) for x, y in tilt(p)]
        s.fill('#00000026', [(x+2, y+2.2+lift) for x, y in tilt(p)])
        s.fill(c, q, edge, w)
    def draw(s, c, w, p): s.line(c, w, tilt(p))
    def draw_dash(s, c, p): s.dash(c, tilt(p))
    def handle(s, x, y, c='#ffffff', edge=INK, r=1.9):
        (x, y), = tilt([(x, y)])
        s.fill(c, [(x-r, y-r), (x+r, y-r), (x+r, y+r), (x-r, y+r)], edge)

# A bodice front lying on its side: hem left, neck and armhole right.
FRONT = way((12, 50), ((10, 38), (10, 22), (13, 11)), (54, 10), ((62, 12), (64, 22), (76, 20)), (88, 29), ((80, 32), (75, 38), (77, 50)), (12, 50))
# A sleeve.
SLEEVE = way((10, 14), (52, 9), ((62, 10), (66, 14), (72, 19)), ((80, 25), (90, 26), (91, 32)), ((90, 40), (78, 40), (70, 46)), ((64, 50), (58, 52), (52, 52)), (10, 47), ((13, 36), (13, 26), (10, 14)))

def grow(p, d):
    """Moves a closed line outwards by d."""
    p = p[:-1] if p[0] == p[-1] else p
    q = [p[0]]
    for v in p[1:]:
        if math.dist(v, q[-1]) > .3: q.append(v)
    p, n = q, len(q)
    area = sum(p[i][0]*p[(i+1) % n][1]-p[(i+1) % n][0]*p[i][1] for i in range(n))
    d = d if area > 0 else -d
    o = []
    for i in range(n):
        a, b, c = p[i-1], p[i], p[(i+1) % n]
        u = ((b[0]-a[0])/math.dist(a, b), (b[1]-a[1])/math.dist(a, b)); v = ((c[0]-b[0])/math.dist(b, c), (c[1]-b[1])/math.dist(b, c))
        m = (u[1]+v[1], -u[0]-v[0]); k = max(1+u[0]*v[0]+u[1]*v[1], .5)
        o.append((b[0]+m[0]/k*d, b[1]+m[1]/k*d))
    return o

# ---- things that stand above the board (screen units, pointing along +x from the tip at 0,0) ----
def pencil(i, x, y, turn, k=1.0, c=('#ffe45c', '#f2b90f', '#c98a06')):
    m = lambda p: move(p, x, y, k, turn)
    i.fill('#00000030', move([(4, 1), (12, -2), (52, -2), (52, 5), (12, 5)], x+1, y+4, k, turn))
    i.fill('#f3d6ad', m([(0, 0), (9, -3.4), (9, 3.4)]), INK)
    i.fill('#2b2f38', m([(0, 0), (3.4, -1.3), (3.4, 1.3)]))
    i.fill(c[0], m([(9, -3.4), (43, -3.4), (43, -1.1), (9, -1.1)]))
    i.fill(c[1], m([(9, -1.1), (43, -1.1), (43, 1.2), (9, 1.2)]))
    i.fill(c[2], m([(9, 1.2), (43, 1.2), (43, 3.4), (9, 3.4)]))
    i.fill(('#eef1f5', '#a9b1bd'), m([(43, -3.4), (47, -3.4), (47, 3.4), (43, 3.4)]), INK)
    i.fill(('#ff9aa6', '#e2596b'), m(way((47, -3.4), (50, -3.4), ((53, -3.4), (53, 3.4), (50, 3.4)), (47, 3.4))), INK)
    i.line(INK, 1, m([(9, -3.4), (43, -3.4)])); i.line(INK, 1, m([(9, 3.4), (43, 3.4)]))

def scissors(i, x, y, turn, k=1.0):
    for side in (1, -1):
        m = lambda p: move([(a, b*side) for a, b in p], x, y, k, turn)
        blade = way((0, 3.2), ((10, 3.6), (20, 1.5), (27, -1.6)), (29, 1.2), ((20, 5), (10, 7), (0, 3.2)))
        i.fill(('#f4f6f9', '#9aa4b2'), m(blade), INK)
    for side, c in ((1, ('#f25b52', '#b81f1f')), (-1, ('#f25b52', '#b81f1f'))):
        m = lambda p: move([(a, b*side) for a, b in p], x, y, k, turn)
        i.line(INK, 4.6, m(way((25, .6), ((30, -2), (33, -4), (37, -6)))))
        i.line(c[0], 2.8, m(way((25, .6), ((30, -2), (33, -4), (37, -6)))))
        r = ring(43, -8.5, 6.6, 5)
        i.line(INK, 5, m(closed(r))); i.line(c[1], 3.2, m(closed(r)))
    (a, b), = move([(24, 0)], x, y, k, turn)
    i.dot(INK, a, b, 1.9*k); i.dot('#dfe4ea', a, b, 1.0*k)

def hand(i, x, y, k=1.0):
    """A hand whose finger points down at x,y."""
    m = lambda p: move(p, x, y, k)
    skin = ('#ffd9bd', '#eda983')
    i.fill('#00000028', ring(x+4, y+1.5, 7*k, 2.4*k))
    # Finger, fist and thumb in one outline, then the folds.
    body = way((0, 0), ((-2.6, 0), (-3.2, -1.6), (-3.2, -4)), (-3.2, -14), ((-5, -15.5), (-8.5, -15), (-8.8, -18)), ((-9.4, -23), (-8, -27), (-5, -30)), (-5, -33), (12, -33), (12, -29), ((15.5, -25), (15.5, -19), (14.4, -14.5)),
               ((14, -11.6), (10.6, -11.2), (9.9, -13)), ((9.4, -10.4), (6.4, -10.2), (5.9, -12.4)), ((5.2, -10.6), (3.4, -10.8), (3, -12)), (3, -4), ((3, -1.6), (2.4, 0), (0, 0)))
    i.fill(skin, m(body), INK, 1.2)
    i.line('#8e5537', 1, m(way((5.9, -12.6), ((5.7, -15), (5.7, -17), (6.2, -19)))))
    i.line('#8e5537', 1, m(way((9.9, -13.2), ((9.8, -15.4), (9.8, -17), (10.2, -18.6)))))
    i.line('#8e5537', 1, m(way((-3, -14), ((-1.4, -16.5), (0, -18), (2.6, -18.4)))))
    i.line('#fff0e4', 1.2, m([(-1.5, -4), (-1.5, -12.5)]))
    i.fill(('#4b78d8', '#25479c'), m([(-6.4, -38), (13.4, -38), (13.4, -31.5), (-6.4, -31.5)]), INK)

def tape(i, pts, w, k=1.0):
    """A tape measure along a smooth line, with its marks."""
    n = len(pts)
    left, right = [], []
    for j in range(n):
        a, b = pts[max(j-1, 0)], pts[min(j+1, n-1)]
        l = math.dist(a, b); nx, ny = -(b[1]-a[1])/l, (b[0]-a[0])/l
        left.append((pts[j][0]+nx*w, pts[j][1]+ny*w)); right.append((pts[j][0]-nx*w, pts[j][1]-ny*w))
    i.fill('#0000002a', [(x+1.5, y+3) for x, y in left + right[::-1]])
    i.fill(('#ffe96b', '#f0bd1c'), left + right[::-1], INK, 1.1)
    d, step, mark = 0, 4.2*k, 0
    for j in range(1, n-1):
        d += math.dist(pts[j-1], pts[j])
        if d >= step*(mark+1):
            mark += 1
            f = 1.75 if mark % 5 == 0 else .95
            i.line(INK if mark % 5 else '#c4261d', 1, [right[j], tuple(r+(l-r)*f/2 for r, l in zip(right[j], left[j]))])

def arrow(i, p, c=('#ff5a4d', '#c91818'), w=5.2, head=9.5):
    """A thick curved arrow along p."""
    a, b = p[-4], p[-1]; l = math.dist(a, b); u = ((b[0]-a[0])/l, (b[1]-a[1])/l); n = (-u[1], u[0])
    L, R = [], []
    for j in range(len(p)-1):
        s, t = p[max(j-1, 0)], p[j+1]; k = math.dist(s, t); q = (-(t[1]-s[1])/k*w/2, (t[0]-s[0])/k*w/2)
        L.append((p[j][0]+q[0], p[j][1]+q[1])); R.append((p[j][0]-q[0], p[j][1]-q[1]))
    tip = (b[0]+u[0]*head*.75, b[1]+u[1]*head*.75)
    o = L + [(b[0]+n[0]*head*.62, b[1]+n[1]*head*.62), tip, (b[0]-n[0]*head*.62, b[1]-n[1]*head*.62)] + R[::-1]
    i.fill('#0000002a', [(x+1.4, y+2.2) for x, y in o]); i.fill(c, o, INK, 1.1)

icons = []
def new(n):
    i = Icon(f'COM_DECKPAGE{n}'); icons.append(i); return i

# F1 Points, Lines
i = new(2); i.board('#fbe3cd', '#eabf98')
c = way((8, 46), ((18, 10), (40, 4), (52, 28)), ((60, 44), (76, 44), (92, 14)))
i.draw('#1f3fd6', 1.9, c)
i.draw('#c4261d', 1.6, [(10, 14), (94, 50)])
i.draw('#141820', 1.3, ring(28, 40, 9, 9) + [(37, 40)])
for x, y in ((8, 46), (52, 28), (92, 14)): i.handle(x, y)
for x, y in ((10, 14), (94, 50)): i.handle(x, y, '#ffd2cc', '#8e1510')
pencil(i, 78, 40, -33, .98)

# F2 Notches, Orientation, Tools
i = new(3); i.board('#ffc766', '#e8932a')
i.flat(('#ffffff', '#dfe5ec'), FRONT)
for a, b in (((34, 10.4), (34, 18)), ((44, 50), (44, 42)), ((12, 31), (19, 31))): i.draw('#c4261d', 2.2, [a, b])
i.draw('#5a6472', 1.1, [(24, 30), (70, 30)]); i.draw('#5a6472', 1.1, [(66, 27.4), (70, 30), (66, 32.6)]); i.draw('#5a6472', 1.1, [(28, 27.4), (24, 30), (28, 32.6)])
arrow(i, ring(119, 25, 17, 15, -100, 48, 16))

# F3 Modification
i = new(4); i.board('#ffd9df', '#f2a0b0')
i.draw_dash('#5a4650', way((10, 46), ((26, 40), (44, 40), (54, 34)), ((66, 27), (76, 20), (92, 12))))
i.draw('#c91818', 2.1, way((10, 46), ((20, 12), (38, 8), (50, 16)), ((62, 24), (78, 26), (92, 12))))
i.draw('#1f3fd6', 1.2, [(54, 34), (50, 16)])
for x, y in ((10, 46), (92, 12)): i.handle(x, y)
i.handle(54, 34, '#f7e8ec', '#5a4650', 1.5); i.handle(50, 16, '#ffdf4a', INK, 2.3)
(hx, hy), = tilt([(51, 15)])
def cursor(i, x, y, k):
    p = [(0, 0), (0, 17), (4.1, 13.4), (7, 20), (10.2, 18.6), (7.3, 12.2), (12.6, 11.8)]
    i.fill('#00000033', move(p, x+2, y+2.6, k)); i.fill(('#ffffff', '#e4e8ee'), move(p, x, y, k), INK, 1.3)
cursor(i, hx+2, hy+1.5, 1.25)
# An eraser.
i.fill('#0000002a', [(104, 50), (124, 44), (130, 50), (110, 57)])
i.fill(('#8fd3f7', '#4aa3d6'), [(103, 43), (112, 40.2), (119, 47), (110, 50.2)], INK); i.fill(('#ffffff', '#dfe5ec'), [(112, 40.2), (121, 37.4), (128, 44), (119, 47)], INK)
i.fill('#2f7fae', [(103, 43), (110, 50.2), (110, 54.6), (103, 47.4)], INK); i.fill('#3b91c2', [(110, 50.2), (119, 47), (119, 51.4), (110, 54.6)], INK); i.fill('#c3c9d2', [(119, 47), (128, 44), (128, 48.4), (119, 51.4)], INK)

# F4 Industrialisation, Piece
i = new(5); i.board('#f4f6f9', '#cfd6df')
S4 = move(SLEEVE, 0, 0, .86, 0, (50, 30))
i.flat(('#ffffff', '#f1f3f6'), grow(S4, 5), '#c91818', 1.6)
i.flat(('#8fe6fb', '#2bb6dc'), S4)
i.draw('#0f5f78', 1.1, [(26, 30), (68, 30)]); i.draw('#0f5f78', 1.1, [(64, 27.6), (68, 30), (64, 32.4)]); i.draw('#0f5f78', 1.1, [(30, 27.6), (26, 30), (30, 32.4)])
hand(i, 71, 33, .88)

# F5 Derived pieces, Folds, CAM
i = new(6); i.board('#ead9ec', '#bf9fc4')
top = way((12, 26), ((12, 20), (12, 15), (13, 9)), (54, 8), ((62, 10), (64, 20), (76, 18)), (84, 24), (12, 26))
low = way((12, 34), (84, 32), ((78, 35), (75, 42), (77, 53)), (12, 53), ((11, 46), (11, 40), (12, 34)))
i.flat(('#ee86f4', '#cc3fd6'), top); i.flat(('#ee86f4', '#cc3fd6'), low)
i.draw_dash('#141820', [(4, 30.2), (96, 28.4)])
scissors(i, 72, 38, -14, .98)

# F6 Grading
i = new(7); i.board('#8fcbe2', '#4b97b8')
for d, c in ((9, '#c91818'), (6, '#f08a1c'), (3, '#1f3fd6')):
    i.draw(c, 1.5, closed(move(FRONT, 1, 1.5, .74 + d*.036, 0, (12, 50))))
i.flat(('#ffffff', '#dfe5ec'), move(FRONT, 1, 1.5, .74, 0, (12, 50)))
g = lambda k: move([(88, 29), (54, 10), (76, 20)], 1, 1.5, k, 0, (12, 50))
for a, b in zip(g(.74), g(1.064)): i.draw(INK, 1.1, [a, b])
for p in g(.74): i.handle(*p, '#ffdf4a', INK, 1.5)

# F7 Evolution system, Nest modification
i = new(8); i.board('#bfe3b8', '#7dba78')
for k, c in ((1.1, '#2c6b30'), (1.05, '#3f8a43')):
    i.draw(c, 1.3, closed(move(FRONT, -4, 2, k, 0, (12, 50))))
i.flat(('#ffffff', '#e3ebe2'), move(FRONT, -4, 2, 1, 0, (12, 50)))
for t, x, y, size in (('S', 48, 38.5, 17), ('M', 68, 37.5, 22), ('L', 90, 36.5, 26)):
    i.text('#7a1210', x+.9, y+.9, size, t); i.text('#e02a20', x, y, size, t)

# F8 Measurements, Assembly, Variants
i = new(9)
table = (60, 30, 80, 34)
x, y, w, h = table
i.fill('#0000002c', [(x+3, y+3.5), (x+w+3, y+3.5), (x+w+3, y+h+3.5), (x+3, y+h+3.5)])
i.fill('#ffffff', [(x, y), (x+w, y), (x+w, y+h), (x, y+h)], INK, 1.2)
i.fill(('#5d87dc', '#3a62b8'), [(x+.6, y+.6), (x+w-.6, y+.6), (x+w-.6, y+8), (x+.6, y+8)])
i.fill('#e8eef8', [(x+.6, y+8), (x+20, y+8), (x+20, y+h-.6), (x+.6, y+h-.6)])
for q in (8, 14.5, 21, 27.5): i.line('#8b94a3', 1, [(x, y+q), (x+w, y+q)])
for q in (20, 40, 60): i.line('#8b94a3', 1, [(x+q, y), (x+q, y+h)])
v = way((8, 60), (8, 22), (17, 18), ((18, 27), (30, 27), (31, 18)), (40, 22), ((36, 29), (38, 35), (44, 36)), (44, 60), (8, 60))
i.fill('#0000002c', [(p+3, q+3) for p, q in v]); i.fill(('#f6e7a8', '#d9bd5a'), v, INK, 1.2)
i.line('#8a732a', 1, [(24, 30), (24, 55)]); i.line('#8a732a', 1, [(22, 33), (24, 30), (26, 33)]); i.line('#8a732a', 1, [(22, 52), (24, 55), (26, 52)])
tape(i, bez((34, 9), (62, -2), (62, 42), (92, 30), 60) + bez((92, 30), (112, 22), (112, 6), (138, 14), 60)[1:], 4.4)

# ~F1 FitNet, Modaris 3D
i = new(10)
def person(i, x, c, k=1.0):
    y = 66
    i.fill('#0000002c', ring(x+2, y, 9*k, 2.2))
    m = lambda p: move(p, x, y, k)
    half = [(3.2, -46), (9, -44), (11, -40), (12.4, -24), (9.6, -23.6), (8, -36), (7, -28), (8.4, -19), (6.6, -1), (1.6, -1), (.8, -17)]
    body = half + [(-a, b) for a, b in half[::-1]]
    i.fill(c, m(body), INK, 1.1); i.fill(c, move(ring(0, -53, 5, 5.8), x, y, k), INK, 1.1)
person(i, 78, ('#ffffff', '#c9d0da'), .82); person(i, 102, ('#ffffff', '#c9d0da'), .94); person(i, 128, ('#ffffff', '#c9d0da'), 1.06)
# A jacket on a stand.
i.fill('#0000002c', ring(38, 66, 24, 3))
i.line(INK, 3.4, [(36, 50), (36, 65)]); i.line(INK, 3.4, [(26, 66), (46, 66)])
half = way((4, 9), (11, 11), ((18, 13), (21, 16), (22.5, 22)), (27, 46), ((25, 48), (22, 48.6), (19.6, 48)), (15.4, 27), ((14.4, 36), (15.4, 46), (17.6, 56)), ((12, 58.4), (5, 59), (0, 59)), (0, 24))
R = [(36+a, b) for a, b in half]; Lf = [(36-a, b) for a, b in half]
i.fill(('#b9a5f2', '#7f66cf'), Lf, INK, 1.2); i.fill(('#a690ea', '#6c52bf'), R, INK, 1.2)
i.fill(('#d6c9fa', '#a18de0'), [(32, 9), (24.6, 13), (28, 24), (36, 30), (36, 24)], INK); i.fill(('#c9b9f7', '#9680d8'), [(40, 9), (47.4, 13), (44, 24), (36, 30), (36, 24)], INK)
for q in (36, 43, 50): i.dot('#ffdf4a', 39.4, q, 1.7)
i.line('#4a358f', 1, [(21.5, 42), (30, 43)]); i.line('#4a358f', 1, [(43, 43), (51, 42)])

if __name__ == '__main__':
    file = pathlib.Path(__file__).parent.parent / 'assets' / 'icons.txt'
    new = {i.name: i.out() for i in icons}
    lines = file.read_text(encoding='utf-8').split('\n')
    file.write_text('\n'.join(new.get(l.split(' ')[0], l) for l in lines), encoding='utf-8', newline='\n')
