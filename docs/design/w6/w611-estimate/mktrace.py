#!/usr/bin/env python3
"""Insert the SM_EST_TRACE statements into crates/sm-scheme-api/src/driver.rs (run from the checkout
root on the clean estimator); `git diff` of the result is trace.patch. measure.sh applies the patch."""
p = 'crates/sm-scheme-api/src/driver.rs'
s = open(p).read()
T = 'if std::env::var_os("SM_EST_TRACE").is_some()'
def put(anchor, text, before=True):
    global s
    assert s.count(anchor) == 1, anchor
    s = s.replace(anchor, (text + anchor) if before else (anchor + text))
put("        let mut total = 0.0;\n        for &t in targets {\n",
    f'        {T} {{ eprintln!("ESTC|{{}}", size.is_some()); }}\n')
put("                total += n;\n                continue;\n",
    f'                {T} {{ eprintln!("ESTV|{{t}}|{{n}}"); }}\n')
put("            total += est.unwrap_or(0.0);\n",
    f'            {T} {{ let pt = plan.target(Target::Volume(t)); let roles: Vec<String> = view.volume_faces(t).iter().flat_map(|&f| plan.roles_of(Target::Surface(f)).into_iter().map(move |r| format!("{{f}}:{{r:?}}"))).collect(); eprintln!("ESTO|{{t}}|{{}}|{{}}|{{}}|{{:?}}|{{:?}}|{{}}", est.unwrap_or(0.0), edges.iter().filter_map(|&e| plan.intervals(e)).map(|c| c.to_string()).collect::<Vec<_>>().join(","), pt.map_or(String::new(), |x| x.scheme.as_str().to_owned()), pt.map(|x| x.selection.clone()), plan.copy_of(Target::Volume(t)).map(|(c, _)| c.root), roles.join(";")); }}\n')
put("        total += face_cells(plan, view, s, size, memo)? * axial;\n",
    f'        {T} {{ eprintln!("ESTF|{{vol}}|{{s}}|{{}}|{{:?}}|{{axial}}", plan.target(Target::Surface(s)).map(|t| t.scheme.as_str().to_owned()).unwrap_or_default(), face_cells(plan, view, s, size, memo)); }}\n')
put("        return Some(sum);\n    }\n    let st = face_stat(plan, view, face)?;",
    f'        {T} {{ eprintln!("ESTA|{{face}}|{{}}|{{sum}}", rec.item.sources.len()); }}\n')
put("        bulk.max(floor)\n",
    f'        {T} {{ eprintln!("ESTT|{{face}}|{{}}|{{}}|{{}}|{{}}|{{}}|{{}}", st.loops, st.nodes, st.area, h, TRI_PER_AREA * st.area * inv_h2, floor); }}\n')
open(p, 'w').write(s)
