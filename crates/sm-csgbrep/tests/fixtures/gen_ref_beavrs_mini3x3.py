#!/usr/bin/env python
"""Generate `ref_beavrs_mini3x3/` (geometry.xml, materials.xml, oracle.json): the BEAVRS assembly
of the refcorpus (`beavrs-assembly`) cut down to a 3x3 lattice of its own universes (fuel rod 15,
guide tube 27, instrument tube 33) in the full 460 cm axial stack, with OpenMC's own answers
recorded by the generator of sm-csgio (`crates/sm-csgio/tests/fixtures/openmc/gen.py`, whose
documentation says how OpenMC is asked). Run with the conda env's python (OpenMC 0.16.0):

    SM_REFCORPUS_DIR=~/.cache/smart-mesh/refcorpus \
      /Users/rodrigo/opt/miniforge/envs/openmc/bin/python gen_ref_beavrs_mini3x3.py [--out DIR]

The deck is `ref_beavrs_assembly/geometry.xml` with only the lattice (3x3, same pitch) and the
x/y bounding planes (+-1.88976) replaced. OpenMC is not needed to run the Rust test.
"""
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GEN = os.path.join(HERE, "..", "..", "..", "sm-csgio", "tests", "fixtures", "openmc")
sys.path.insert(0, GEN)
import gen  # noqa: E402

NAME = "ref_beavrs_mini3x3"
PITCH = 1.25984
HALF = 1.5 * PITCH  # 1.88976
# Rows from the top (highest y): asymmetric so a row/column mix-up is visible to the oracle.
ROWS = ["15 27 15", "15 33 27", "15 15 15"]


def mini_model():
    spec = gen.ref_deck(
        "beavrs-assembly",
        ((-HALF, -HALF, 0.0), (HALF, HALF, 460.0)),
        [((-HALF, 0.3, 100.0), (1, 0, 0)), ((0.2, -HALF, 200.0), (0, 1, 0)), ((-1.8, -1.8, 5.0), (0.05, 0.05, 1.0))],
    )
    g = spec.raw_geometry
    g = re.sub(r"<dimension>17 17</dimension>", "<dimension>3 3</dimension>", g)
    g = re.sub(r"<lower_left>[^<]*</lower_left>", "<lower_left>%r %r</lower_left>" % (-HALF, -HALF), g)
    g = re.sub(r"<universes>.*?</universes>", "<universes>\n" + "\n".join(ROWS) + "\n</universes>", g, flags=re.S)
    g = g.replace('coeffs="-10.70864"', 'coeffs="%r"' % -HALF).replace('coeffs="10.70864"', 'coeffs="%r"' % HALF)
    spec.raw_geometry = g
    return spec


gen.MODELS[NAME] = mini_model


def run(outdir):
    spec = gen.build_spec(NAME)
    work = tempfile.mkdtemp(prefix="smcsg_omc_")
    prev = {s: signal.signal(s, lambda *_: sys.exit(1)) for s in (signal.SIGINT, signal.SIGTERM)}
    try:
        gen.write_model(spec, work)
        gen.write_support(work)
        dest = os.path.join(outdir, NAME)
        os.makedirs(dest, exist_ok=True)
        shutil.copy(os.path.join(work, "materials.xml"), os.path.join(dest, "materials.xml"))
        gen.rewrite_materials_xs(os.path.join(work, "materials.xml"))
        env = {**os.environ, "TMPDIR": work, "TEMP": work, "TMP": work}
        subprocess.run([sys.executable, os.path.abspath(__file__), "--oracle", work], check=True, cwd=work, env=env)
        for fn in ("geometry.xml", "oracle.json"):
            shutil.copy(os.path.join(work, fn), os.path.join(dest, fn))
        print("wrote", dest)
    finally:
        for s, h in prev.items():
            signal.signal(s, h)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "--oracle":
        os.chdir(sys.argv[2])
        gen.oracle(sys.argv[2], NAME)
    else:
        out = sys.argv[sys.argv.index("--out") + 1] if "--out" in sys.argv else HERE
        run(out)
