import os, sys, traceback
import openmc, openmc.examples as ex

out = sys.argv[1]
for name in ["pwr_pin_cell", "pwr_core", "pwr_assembly", "slab_mg", "random_ray_pin_cell", "random_ray_lattice",
             "random_ray_three_region_cube", "random_ray_three_region_cube_with_detectors", "sphere_with_shielded_pocket"]:
    d = os.path.join(out, "ex-" + name)
    os.makedirs(d, exist_ok=True)
    try:
        openmc.reset_auto_ids()
        m = getattr(ex, name)()
        m.geometry.export_to_xml(os.path.join(d, "geometry.xml"))
        mats = list(m.geometry.get_all_materials().values())
        openmc.Materials(mats).export_to_xml(os.path.join(d, "materials.xml"))
        m.export_to_model_xml(os.path.join(d, "model.xml"))
        print("ok", name, len(mats), len(m.materials))
    except Exception:
        print("FAIL", name)
        traceback.print_exc()
