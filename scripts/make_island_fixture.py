#!/usr/bin/env python3
"""Generate fixtures/island_in_hole.stl: a solid island inside a hole.

The shape is a tube (outer radius 18, bore radius 10, 10 mm tall) with a 10 x 10 x 10
pillar standing in its bore. Every layer's cross-section is three loops: the tube's
outside, the bore - a hole - and the pillar, which is a solid island inside that hole.

Why this fixture exists (HFW docs/BUGS.md, B-2): region_from_contours used to resolve a
layer by unioning every counter-clockwise contour and subtracting every clockwise one,
which cannot express that nesting. The union swallowed the pillar (it lies inside the
tube's outline) and the bore then removed it, so the plan had two rings where the layer
has three. The 3DBenchy's stern hatch rim is the same shape and lost 2 mm of wall to it.
The corpus job `island-in-hole` runs this file so the case cannot regress silently.

Every group of triangles is oriented against a stated desired normal, because a bore's
wall faces *into* the hole: an "outward from the axis" rule would invert it. A final
orientation pass walks the closed mesh and flips whatever is left inconsistent, so the
result is a coherently wound closed surface rather than a soup that happens to render.

    scripts/make_island_fixture.py            # rewrites fixtures/island_in_hole.stl
    sha256sum fixtures/island_in_hole.stl     # must be stable between runs
"""

import collections
import os
import struct
import sys

import numpy as np

N, RO, RI, P, H = 96, 18.0, 10.0, 5.0, 10.0
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(HERE, "fixtures", "island_in_hole.stl")
HEADER = b"island in hole: a solid island inside a bore"


def write_stl(path, tris):
    tris = np.asarray(tris, dtype=float)
    with open(path, "wb") as f:
        f.write(HEADER.ljust(80, b" "))
        f.write(struct.pack("<I", len(tris)))
        for t in tris:
            n = np.cross(t[1] - t[0], t[2] - t[0])
            length = np.linalg.norm(n)
            n = n / length if length else n
            f.write(struct.pack("<3f", *n))
            for v in t:
                f.write(struct.pack("<3f", *v))
            f.write(b"\0\0")


def ring(n, r, z):
    a = np.arange(n) * 2 * np.pi / n
    return np.stack([r * np.cos(a), r * np.sin(a), np.full(n, z)], 1)


def orient(tris, want):
    """Flip any triangle whose normal disagrees with want(centroid, normal)."""
    tris = np.asarray(tris, dtype=float).reshape(-1, 3, 3)
    n = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    c = tris.mean(1)
    ok = np.array([np.dot(want(ci, ni), ni) >= 0 for ci, ni in zip(c, n)])
    tris[~ok] = tris[~ok][:, ::-1]
    return tris


def coherent(tris):
    """BFS over shared edges, flipping triangles until the closed mesh winds one way."""
    tris = np.array(tris, dtype=float)
    key = lambda p: tuple(np.round(p, 6))
    edges = collections.defaultdict(list)
    for i, t in enumerate(tris):
        for a, b in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
            edges[tuple(sorted((key(a), key(b)), key=str))].append(i)
    bad = [e for e, v in edges.items() if len(v) != 2]
    if bad:
        sys.exit("%d edges are not shared by exactly two triangles" % len(bad))
    seen = np.zeros(len(tris), dtype=bool)
    for start in range(len(tris)):
        if seen[start]:
            continue
        seen[start] = True
        stack = [start]
        while stack:
            i = stack.pop()
            t = tris[i]
            for a, b in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
                e = tuple(sorted((key(a), key(b)), key=str))
                other = edges[e][0] if edges[e][1] == i else edges[e][1]
                if seen[other]:
                    continue
                u = tris[other]
                # a manifold neighbour traverses the shared edge the other way round
                same = any(
                    key(u[p]) == key(a) and key(u[(p + 1) % 3]) == key(b) for p in range(3)
                )
                if same:
                    tris[other] = u[::-1]
                seen[other] = True
                stack.append(other)
    return tris


def build():
    tris = []
    outer = [ring(N, RO, 0.0), ring(N, RO, H)]
    inner = [ring(N, RI, 0.0), ring(N, RI, H)]
    walls = []
    for i in range(N):
        j = (i + 1) % N
        walls.append([outer[0][i], outer[0][j], outer[1][j]])
        walls.append([outer[0][i], outer[1][j], outer[1][i]])
        walls.append([inner[0][i], inner[0][j], inner[1][j]])
        walls.append([inner[0][i], inner[1][j], inner[1][i]])
    walls = np.array(walls)
    half = len(walls) // 2
    tris.append(orient(walls[:half], lambda c, n: np.array([c[0], c[1], 0.0])))
    tris.append(orient(walls[half:], lambda c, n: np.array([-c[0], -c[1], 0.0])))

    for zb, sign in ((0.0, -1.0), (H, 1.0)):
        o, i_ = ring(N, RO, zb), ring(N, RI, zb)
        cap = []
        for k in range(N):
            m = (k + 1) % N
            cap.append([o[k], o[m], i_[m]])
            cap.append([o[k], i_[m], i_[k]])
        tris.append(orient(np.array(cap), lambda c, n, s=sign: np.array([0.0, 0.0, s])))

    c = [(-P, -P), (P, -P), (P, P), (-P, P)]
    bot = np.array([[c[i][0], c[i][1], 0.0] for i in range(4)])
    top = np.array([[c[i][0], c[i][1], H] for i in range(4)])
    tris.append(
        orient(
            np.array([[bot[0], bot[1], bot[2]], [bot[0], bot[2], bot[3]]]),
            lambda c, n: np.array([0.0, 0.0, -1.0]),
        )
    )
    tris.append(
        orient(
            np.array([[top[0], top[1], top[2]], [top[0], top[2], top[3]]]),
            lambda c, n: np.array([0.0, 0.0, 1.0]),
        )
    )
    side = []
    for k in range(4):
        m = (k + 1) % 4
        side.append([bot[k], bot[m], top[m]])
        side.append([bot[k], top[m], top[k]])
    tris.append(orient(np.array(side), lambda c, n: np.array([c[0], c[1], 0.0])))
    return coherent(np.concatenate(tris, 0))


def main():
    tris = build()
    write_stl(OUT, tris)
    volume = abs(np.sum(np.einsum("ij,ij->i", tris[:, 0], np.cross(tris[:, 1], tris[:, 2])))) / 6
    exact = np.pi * (RO ** 2 - RI ** 2) * H + (2 * P) ** 2 * H
    print("%s: %d triangles, %.2f mm3 (exact shape %.2f)" % (OUT, len(tris), volume, exact))


if __name__ == "__main__":
    main()
