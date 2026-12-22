
# W6-15 PROTOA results (408s, jobs 9, seeds 1,2,3, n/case/seed 4000, warps 0.00775,0.02,0.05,0.2)

Columns per rule: lines / wrong cell / lost / repeated (more consecutive sub-1e-9 crossings than the line has fan events there, +1) / chord error over B=8 eps R / INFO only: chord error over B/sin(alpha_min) / worst chord error (right sequences only). A start_* line fails if ANY candidate start cell fails

| geom | kind | today |
|---|---|---|
| a | apex | 11736 / 0 / 9444 / 7318 / 52 / 0 / 8.74e-12 |
| a | spoke | 11499 / 13 / 3597 / 2442 / 1496 / 0 / 1.82e-06 |
| a | triplane | 11700 / 0 / 0 / 0 / 8052 / 0 / 1.31e-06 |
| a | parallel | 11424 / 0 / 1857 / 1857 / 165 / 0 / 7.98e-12 |
| a | touch | 11736 / 0 / 10651 / 8189 / 17 / 0 / 2.90e-11 |
| a | edge | - |
| a | start_apex | 11736 / 0 / 10308 / 5122 / 0 / 0 / 1.13e-14 |
| a | start_spoke | 11412 / 813 / 305 / 117 / 3115 / 90 / 7.71e-07 |
| a | start_edge | - |
| a | limit | 11736 / 0 / 10011 / 8462 / 30 / 1 / 8.72e-12 |
| a | scatter | 11736 / 16 / 4325 / 3232 / 230 / 0 / 2.10e-11 |

Starts on the surface (start_*): lines on which EVERY candidate start cell fails (the others fail only from the wrong located cell): a/start_apex/today: 5122; a/start_spoke/today: 3133

Judged lines per (geometry, warp, offset, seed): min 4344, max 4389, cases x seeds 24

Totals: today: lines 104715, wrong 842, lost 50498, repeated 36739, chord 13157, chord(info, conditioned bound) 91
Skipped before judging (reference-only reasons: line runs in a fan triangle, chord within a factor 2 of 1e-9, or a generator without a line): a: 873 ref-skipped, 36 not generated

## First failing line per (geometry, kind, rule)

- ('a', 'apex', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "apex", "i": 50, "P0": [0.4497510088069839, 0.5726954437493993, 2.483821315575049e-05], "d": [-0.6176313519039575, -0.7864677437643709, -3.4109671506814904e-05], "limits": [], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": 0, "ref": [[0, 1.99969]], "trk": [[0, 0.728187]]}}
- ('a', 'limit', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "limit", "i": 25, "P0": [0.061060934343124235, 0.4906048341851806, 8.470862033181931e-08], "d": [-0.12350760681506502, -0.9923436254941057, -1.7133964762147558e-07], "limits": [0.4943900698715958, 0.49439624063562354], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": 0, "ref": [[0, 1.50211]], "trk": [[0, 0.49439]]}}
- ('a', 'parallel', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "parallel", "i": 30, "P0": [-0.01611659143310793, 0.31716634718118525, 2.0943228346606404e-06], "d": [0.05074884047502827, -0.9987114473895599, -6.594727804376656e-06], "limits": [], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": 1, "ref": [[1, 0.317576], [0, 7.83762e-09], [1, 1.00129]], "trk": [[1, 0.317576], [0, 7.83763e-09]]}}
- ('a', 'scatter', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "scatter", "i": 2, "P0": [-0.637745394681428, -0.2408611172356836, -0.6318382310370894], "d": [0.377188356890305, -0.1896337446735754, 0.9065141953149267], "limits": [], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": null, "ref": [[1, 0.747033]], "trk": []}}
- ('a', 'spoke', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "spoke", "i": 0, "P0": [0.3883989599392985, -0.38839896021569154, 0.0030100929293612115], "d": [-0.7070961635168588, 0.7070961640200436, -0.005479997069284582], "limits": [], "judgement": {"lost": false, "wrong": false, "chord": true, "repeat": false, "err": 7.600831075649239e-11, "info": null, "start": 1, "ref": [[1, 0.549287], [0, 1.41423]], "trk": [[1, 0.549287], [0, 1.41423]]}}
- ('a', 'start_apex', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "start_apex", "i": 0, "P0": [0.0, 0.0, 0.0], "d": [0.054247260875195304, 0.9985275332637292, 1.3382464690845911e-06], "limits": [], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": 0, "ref": [[0, 1.00147]], "trk": []}}
- ('a', 'start_spoke', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "start_spoke", "i": 0, "P0": [-0.18988086410223684, -0.18988086410223684, 0.0014715766967923355], "d": [0.707096286644921, 0.7070960443969388, -0.00547954479551339], "limits": [], "judgement": {"lost": false, "wrong": false, "chord": true, "repeat": false, "err": 8.043565813409259e-14, "info": null, "start": 0, "ref": [[1, 0.268547], [0, 1.41422]], "trk": [[1, 0.268547], [0, 1.41422]]}}
- ('a', 'touch', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "touch", "i": 125, "P0": [-0.3189708564078272, 0.30558963102385084, -5.040756673047342e-09], "d": [0.7220908508409349, -0.6917982387458171, 1.1411338063653757e-08], "limits": [], "judgement": {"lost": true, "wrong": false, "chord": false, "repeat": true, "err": 0.0, "info": "cap", "start": 1, "ref": [[1, 1.8266]], "trk": [[1, 0.441732]]}}
- ('a', 'triplane', 'today'): {"case": "a/0.00775/origin", "seed": 1, "kind": "triplane", "i": 1, "P0": [0.6486189886909178, 0.24152426323695486, 0.001871818144772489], "d": [0.24286093128134298, -0.9700319847321466, -0.007517755899971101], "limits": [], "judgement": {"lost": false, "wrong": false, "chord": true, "repeat": false, "err": 4.461309099923483e-11, "info": null, "start": 1, "ref": [[1, 0.63663], [0, 0.64325]], "trk": [[1, 0.63663], [0, 0.64325]]}}
