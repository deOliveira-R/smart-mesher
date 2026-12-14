import json, subprocess, sys, os
# usage: fullerr.py <dir> <script> <binary> : run, print the whole first diagnostic message (untruncated)
d, s, b = sys.argv[1:4]
o = subprocess.run([b, "--json", "run", s], cwd=d, capture_output=True, text=True).stdout
j = json.loads(o)
print(j["error"]["data"]["diagnostics"][0]["message"] if "error" in j else "ok")
