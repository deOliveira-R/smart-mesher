import sys, subprocess, os
# usage: exp_walls.py <deck> <route hex|wedge> <pitch> <pp,pg> [<pp,pg> ...]
# For each (pp, pg): build the script (import, size set-up, wall counts, mesh.auto or the wedge schemes, plan dump),
# run it with the release binary, and print the class counts of classes.py. Needs SM_BIN, SCRATCH in the environment.
S = os.environ["SCRATCH"]
B = os.environ["SM_BIN"]
here = os.path.dirname(os.path.abspath(__file__))
W = os.path.dirname(here)
deck, route, pitch = sys.argv[1], sys.argv[2], sys.argv[3]
for v in sys.argv[4:]:
    pp, pg = v.split(",")
    tag = f"{route}_w{pp}_{pg}"
    wf = os.path.join(S, f"walls_{pp}_{pg}.txt")
    subprocess.run([sys.executable, "-I", os.path.join(here, "walls.py"), pp, pg, pitch, wf], check=True)
    base = "size_thick_z.txt" if route == "hex" else "size_thick_z_wedge.txt"
    sz = os.path.join(S, f"size_{tag}.txt")
    # the wedge file ends with the scheme assignments: walls must come before them, they are plain counts either way
    open(sz, "w").write(open(os.path.join(W, "exit-assembly", base)).read() + "\n" + open(wf).read())
    r = subprocess.run([sys.executable, "-I", os.path.join(S, "mk.py"), deck, tag, sz, "default" if route == "hex" else "none",
                        os.path.join(S, "plan_head.smesh"), os.path.join(here, "dump_plan.smesh")], capture_output=True, text=True)
    wd = r.stdout.split()[0]
    subprocess.run(["bash", os.path.join(S, "run1.sh"), wd, tag + ".smesh", B])
    pr = os.path.join(wd, tag + ".smesh.prints.txt")
    print("==", tag)
    subprocess.run([sys.executable, "-I", os.path.join(here, "classes.py"), pr] + (["--detail"] if os.environ.get("DETAIL") else []))
