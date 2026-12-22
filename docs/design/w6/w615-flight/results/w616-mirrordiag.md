| geometry | boundary faces at the leg's start | `repeated` with the mean-plane mirror | with the triangle mirror: passes | with the triangle mirror: repeated | with the triangle mirror: other failure | with the triangle mirror: skip |
|---|---|---|---|---|---|---|
| e | 1 | 14 | 14 | 0 | 0 | 0 |
| e | 2 | 4 | 4 | 0 | 0 | 0 |
| e | 3+ | 6 | 5 | 1 | 0 | 0 |
| f | 1 | 57 | 57 | 0 | 0 | 0 |
| f | 2 | 12 | 11 | 1 | 0 | 0 |
| f | 3+ | 37 | 28 | 9 | 0 | 0 |

First line of each cell (case, seed, kind, line):
- ('e', 1, 'passes'): ('e/0.00775/offset', 3, 'reflect/apex', 86)
- ('e', 2, 'passes'): ('e/0.02/offset', 1, 'reflect/edge', 23)
- ('e', 3, 'passes'): ('e/0.02/origin', 2, 'reflect/vertex', 25)
- ('e', 3, 'repeated'): ('e/0.2/offset', 3, 'reflect/vertex', 81)
- ('f', 1, 'passes'): ('f/0.02/origin', 2, 'reflect/vertex', 33)
- ('f', 2, 'passes'): ('f/0.00775/offset', 3, 'reflect/edge', 88)
- ('f', 2, 'repeated'): ('f/0.05/offset', 1, 'reflect/edge', 80)
- ('f', 3, 'passes'): ('f/0.02/offset', 1, 'reflect/vertex', 82)
- ('f', 3, 'repeated'): ('f/0.05/origin', 1, 'reflect/vertex', 5)
