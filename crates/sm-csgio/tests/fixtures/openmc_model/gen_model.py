#!/usr/bin/env python
"""Generate the single-file `model.xml` fixtures of sm-csgio (W5 INT-MODELXML).

Run with the conda env's python (OpenMC 0.16.0):

    /Users/rodrigo/opt/miniforge/envs/openmc/bin/python gen_model.py [--out DIR] [NAME ...]

For each of the nine decks of `openmc.examples` this writes `<name>/model.xml` (OpenMC's own
`Model.export_to_model_xml`) and the same model as the two-file pair `<name>/geometry.xml` and
`<name>/materials.xml` (real nuclides, the way OpenMC exports them). The Rust test
`tests/it/model_xml.rs` imports both and compares `ImportedCsg::content_hash()`. There is no
`oracle.json` here: the oracle of the eight small decks lives in `../openmc/ex_<name>/` (`gen.py`,
dummy multi-group materials). `pwr_core` (a whole core) is a refused row at the scale cap.

`<cross_sections>` keeps its file name only. Nothing is left behind: the models are built and exported in a scratch directory (some examples
write `mgxs.h5` into the working directory).
"""
import argparse
import os
import re
import shutil
import tempfile
import warnings

warnings.filterwarnings("ignore")

HERE = os.path.dirname(os.path.abspath(__file__))
NAMES = [
    "pwr_pin_cell",
    "pwr_core",
    "pwr_assembly",
    "slab_mg",
    "random_ray_pin_cell",
    "random_ray_lattice",
    "random_ray_three_region_cube",
    "random_ray_three_region_cube_with_detectors",
    "sphere_with_shielded_pocket",
]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("names", nargs="*")
    ap.add_argument("--out", default=HERE)
    a = ap.parse_args()
    import openmc
    import openmc.examples as ex

    out = os.path.abspath(a.out)
    for name in a.names or NAMES:
        work = tempfile.mkdtemp(prefix="smcsg_model_")
        try:
            os.chdir(work)
            openmc.reset_auto_ids()
            m = getattr(ex, name)()
            m.geometry.export_to_xml("geometry.xml")
            openmc.Materials(list(m.geometry.get_all_materials().values())).export_to_xml("materials.xml")
            m.export_to_model_xml("model.xml")
            dest = os.path.join(out, name)
            os.makedirs(dest, exist_ok=True)
            for fn in ("model.xml", "geometry.xml", "materials.xml"):
                with open(os.path.join(work, fn)) as f:
                    text = f.read()
                # The examples record the absolute path of the library they wrote into the scratch
                # directory; keep the file name only, so the bytes do not depend on the machine.
                text = re.sub(r"<cross_sections>[^<]*/([^/<]+)</cross_sections>", r"<cross_sections>\1</cross_sections>", text)
                with open(os.path.join(dest, fn), "w") as f:
                    f.write(text)
            print("wrote", dest)
        finally:
            os.chdir(HERE)
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
