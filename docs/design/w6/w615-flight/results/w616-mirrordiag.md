# W6-16 mirrordiag: the `reflect` lines `flight2x` flags `repeated` or `noface`

Flagged lines by boundary faces at the leg's start (3+ = three or more)

| geometry | flag | faces | lines |
|---|---|---|---|
| e | noface | 1 | 11 |
| e | noface | 2 | 1 |
| e | repeated | 1 | 9 |
| e | repeated | 2 | 3 |
| e | repeated | 3+ | 6 |
| f | noface | 1 | 38 |
| f | noface | 2 | 4 |
| f | noface | 3+ | 4 |
| f | repeated | 1 | 35 |
| f | repeated | 2 | 8 |
| f | repeated | 3+ | 33 |

| geometry | flag (harness) | outcome | as the harness | tri mirror | tri face | tri face + tri mirror |
|---|---|---|---|---|---|---|
| e | noface | noface | 12 | 0 | 0 | 0 |
| e | noface | passes | 0 | 12 | 6 | 12 |
| e | noface | stuck (20 zero legs in a row) | 0 | 0 | 6 | 0 |
| e | repeated | 4 to 19 zero legs, then advances, no failure | 1 | 0 | 1 | 0 |
| e | repeated | 4 to 19 zero legs, then noface | 3 | 0 | 0 | 0 |
| e | repeated | corner: 3 zero legs, then advances, no failure | 8 | 1 | 4 | 1 |
| e | repeated | corner: 3 zero legs, then noface | 2 | 0 | 0 | 0 |
| e | repeated | passes | 0 | 17 | 0 | 17 |
| e | repeated | stuck (20 zero legs in a row) | 4 | 0 | 13 | 0 |
| f | noface | noface | 46 | 2 | 0 | 0 |
| f | noface | passes | 0 | 44 | 16 | 45 |
| f | noface | stuck (20 zero legs in a row) | 0 | 0 | 30 | 1 |
| f | repeated | 4 to 19 zero legs, then advances, no failure | 10 | 0 | 10 | 0 |
| f | repeated | 4 to 19 zero legs, then noface | 8 | 0 | 0 | 0 |
| f | repeated | corner: 3 zero legs, then advances, no failure | 13 | 7 | 10 | 7 |
| f | repeated | corner: 3 zero legs, then another failure | 1 | 0 | 1 | 0 |
| f | repeated | corner: 3 zero legs, then noface | 14 | 0 | 0 | 0 |
| f | repeated | passes | 0 | 68 | 0 | 68 |
| f | repeated | stuck (20 zero legs in a row) | 30 | 1 | 55 | 1 |

Lines that some variant neither passes nor ends with `noface`, or that the harness' own mirror leaves stuck:
- e/0.00775/offset, seed 3, reflect/apex, line 86 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.02/offset, seed 1, reflect/edge, line 23 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.02/origin, seed 2, reflect/vertex, line 25 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.05/offset, seed 2, reflect/apex, line 53 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.05/origin, seed 3, reflect/edge, line 87 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- e/0.05/origin, seed 3, reflect/vertex, line 70 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- e/0.2/offset, seed 1, reflect/edge, line 57 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 1, reflect/face, line 77 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 1, reflect/vertex, line 41 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 2, reflect/edge, line 73 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 3, reflect/edge, line 11 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 3, reflect/face, line 89 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/offset, seed 3, reflect/vertex, line 81 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: corner: 3 zero legs, then advances, no failure; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- e/0.2/origin, seed 1, reflect/edge, line 62 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- e/0.2/origin, seed 1, reflect/face, line 73 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 1, reflect/vertex, line 26 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 2, reflect/face, line 56 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 2, reflect/vertex, line 34 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/edge, line 40 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/edge, line 96 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/face, line 24 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/vertex, line 57 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/vertex, line 65 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- e/0.2/origin, seed 3, reflect/vertex, line 80 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.00775/offset, seed 3, reflect/edge, line 88 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.02/offset, seed 1, reflect/vertex, line 82 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.02/offset, seed 2, reflect/vertex, line 97 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.02/origin, seed 2, reflect/vertex, line 33 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.05/offset, seed 1, reflect/apex, line 96 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 1, reflect/edge, line 74 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 1, reflect/edge, line 80 (noface): as the harness: noface; tri mirror: noface; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 1, reflect/face, line 87 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 1, reflect/vertex, line 36 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 2, reflect/edge, line 65 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/offset, seed 2, reflect/vertex, line 51 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.05/offset, seed 3, reflect/edge, line 41 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 1, reflect/apex, line 40 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 1, reflect/apex, line 91 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 1, reflect/edge, line 45 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 1, reflect/face, line 97 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 1, reflect/vertex, line 5 (noface): as the harness: noface; tri mirror: noface; tri face: stuck (20 zero legs in a row); tri face + tri mirror: stuck (20 zero legs in a row)
- f/0.05/origin, seed 3, reflect/edge, line 11 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.05/origin, seed 3, reflect/edge, line 26 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/apex, line 10 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/apex, line 53 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/edge, line 0 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/edge, line 1 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/edge, line 7 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/edge, line 35 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/edge, line 99 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/face, line 25 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/face, line 89 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/face, line 93 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/vertex, line 9 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/vertex, line 48 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/offset, seed 1, reflect/vertex, line 52 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/vertex, line 53 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/offset, seed 1, reflect/vertex, line 57 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/vertex, line 68 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 1, reflect/vertex, line 82 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/apex, line 34 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/apex, line 53 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 27 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 40 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 46 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 60 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 75 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/edge, line 79 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/face, line 83 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 3 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 4 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 11 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 22 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 26 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 46 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 2, reflect/vertex, line 59 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/apex, line 4 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/apex, line 25 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/apex, line 92 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/edge, line 5 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/edge, line 25 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/edge, line 60 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/edge, line 84 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/face, line 87 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 10 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 38 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 60 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 61 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 64 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/offset, seed 3, reflect/vertex, line 69 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/edge, line 33 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/edge, line 39 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/face, line 41 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/face, line 57 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/face, line 65 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/vertex, line 11 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/vertex, line 25 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/vertex, line 36 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/vertex, line 56 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: stuck (20 zero legs in a row); tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: stuck (20 zero legs in a row)
- f/0.2/origin, seed 1, reflect/vertex, line 63 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 1, reflect/vertex, line 64 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/origin, seed 1, reflect/vertex, line 68 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/origin, seed 1, reflect/vertex, line 84 (repeated): as the harness: corner: 3 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/apex, line 54 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/edge, line 3 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/edge, line 15 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/edge, line 18 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/edge, line 40 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/face, line 99 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 2 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 46 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 48 (repeated): as the harness: 4 to 19 zero legs, then advances, no failure; tri mirror: passes; tri face: 4 to 19 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 80 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/origin, seed 2, reflect/vertex, line 92 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 96 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 2, reflect/vertex, line 98 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/apex, line 39 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/apex, line 65 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/apex, line 71 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/apex, line 87 (repeated): as the harness: 4 to 19 zero legs, then noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/edge, line 22 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: corner: 3 zero legs, then advances, no failure; tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/edge, line 59 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/edge, line 84 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/face, line 3 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/face, line 14 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/vertex, line 20 (repeated): as the harness: corner: 3 zero legs, then another failure; tri mirror: corner: 3 zero legs, then advances, no failure; tri face: corner: 3 zero legs, then another failure; tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/origin, seed 3, reflect/vertex, line 23 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: corner: 3 zero legs, then advances, no failure; tri face: stuck (20 zero legs in a row); tri face + tri mirror: corner: 3 zero legs, then advances, no failure
- f/0.2/origin, seed 3, reflect/vertex, line 26 (repeated): as the harness: stuck (20 zero legs in a row); tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/vertex, line 41 (noface): as the harness: noface; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
- f/0.2/origin, seed 3, reflect/vertex, line 95 (repeated): as the harness: corner: 3 zero legs, then advances, no failure; tri mirror: passes; tri face: stuck (20 zero legs in a row); tri face + tri mirror: passes
