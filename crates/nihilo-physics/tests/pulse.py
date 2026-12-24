"""Copper on a board while a current lasts, by finite elements (scikit-fem) in its cross-section.

Reads a list of cases as JSON, each with width_mm, copper_um, board_mm, amps, start_c and a list
of seconds; writes the temperatures of the copper. The copper is a line of elements on top of
the laminate, no heat leaves the board. Half of the section, for it is the same on both sides.
"""

import json
import sys

import numpy as np
import scipy.sparse as sp
from scipy.sparse.linalg import splu
from skfem import Basis, BilinearForm, ElementQuad1, FacetBasis, LinearForm, MeshQuad

ALONG, ACROSS, LAMINATE, COPPER = 0.81, 0.29, 1.9e6, 3.45e6
RHO, MORE = 1.724e-8, 3.93e-3
STEPS = 10


def points(stretches, finest, ratio):
    """Fine at one end of each stretch, coarser away from it."""
    out = [stretches[0][0]]
    for low, high, fine_low, fine_high, coarsest in stretches:
        up, down = [low], [high]
        a, b = finest if fine_low else coarsest, finest if fine_high else coarsest
        while up[-1] + a < down[-1] - b:
            if a <= b:
                up.append(up[-1] + a)
                a = min(a * ratio, coarsest)
            else:
                down.append(down[-1] - b)
                b = min(b * ratio, coarsest)
        out += up[1:] + down[::-1]
    return np.unique(np.array(out))


def solve(case):
    half, foil = case["width_mm"] * 5e-4, case["copper_um"] * 1e-6
    thick, far = case["board_mm"] * 1e-3, 0.06
    x = points([(0.0, half, False, True, half / 6), (half, far, True, False, 2e-3)], min(half / 40, 5e-6), 1.3)
    y = points([(0.0, thick, False, True, 1.5e-4)], 3e-6, 1.3)
    basis = Basis(MeshQuad.init_tensor(x, y), ElementQuad1())
    on_foil = FacetBasis(basis.mesh, ElementQuad1(), facets=lambda p: (abs(p[1] - thick) < 1e-9) & (p[0] < half))

    @BilinearForm
    def stores(u, v, _):
        return u * v

    @BilinearForm
    def conducts(u, v, _):
        return ALONG * u.grad[0] * v.grad[0] + ACROSS * u.grad[1] * v.grad[1]

    @LinearForm
    def one(v, _):
        return v

    mass = LAMINATE * stores.assemble(basis) + COPPER * foil * stores.assemble(on_foil)
    stiff = conducts.assemble(basis)
    share = one.assemble(on_foil)
    # Copper is at one temperature across its width: it conducts a thousand times better.
    foil_nodes = np.flatnonzero(share)
    rest = np.setdiff1d(np.arange(len(share)), foil_nodes)
    column = np.zeros(len(share), dtype=int)
    column[rest] = np.arange(1, len(rest) + 1)
    tie = sp.csr_matrix((np.ones(len(share)), (np.arange(len(share)), column)))
    mass, stiff = (tie.T @ m @ tie for m in (mass, stiff))
    watts = case["amps"] ** 2 * RHO / (2 * half * foil) / 2
    grow = sp.csr_matrix(([watts * MORE], ([0], [0])), shape=mass.shape)
    push = np.zeros(mass.shape[0])
    push[0] = watts * (1 + MORE * (case["start_c"] - 20))
    out, now, u = [], 0.0, np.zeros(mass.shape[0])
    gamma = 1 - 0.5**0.5
    for goal in case["seconds"]:
        first = now or 1e-4 * goal
        ends = np.geomspace(first, goal, 2 + int(np.log2(goal / first)))
        for a, b in zip(np.concatenate([[now], ends[now > 0 :]]), ends[now > 0 :]):
            # Steps of one length share a matrix; Alexander's SDIRK2.
            h = (b - a) / STEPS
            lu = splu((mass / (gamma * h) + stiff - grow).tocsc())
            for _ in range(STEPS):
                early = lu.solve(mass @ u / (gamma * h) + push)
                base = u + (1 - gamma) / gamma * (early - u)
                u = lu.solve(mass @ base / (gamma * h) + push)
        now = goal
        out.append(case["start_c"] + u[0])
    return out


json.dump([solve(c) for c in json.load(sys.stdin)], sys.stdout)
