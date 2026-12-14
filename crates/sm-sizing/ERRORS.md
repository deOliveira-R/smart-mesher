# sm-sizing codes (`mesh.*`)

`IiaSolver` reports a budget that stopped it as an `Infeasible` whose `reason` starts with a code
(`Infeasible` has no code field; the frozen `sm-scheme-api` carries the text). The planner's
message is `infeasible: <code>: <message> (constraints [...], entities [...])`. Neither code
claims that no assignment exists: the reference solver also found none and feasibility is
unproven. The message names the cap and its value.

| Code | Raised when | What to do |
|---|---|---|
| `mesh.iia_node_budget` | the branch-and-bound search of a component used up `IiaSolver::max_nodes` (default 400 000) before it found any feasible assignment, and the reference solver found none either (the message gives `max_nodes` and the class count) | raise `max_nodes` (cost grows with the budget), or relax the rows that couple the component (a hard count, a parity row) |
| `mesh.iia_component_size` | a component has more classes than `IiaSolver::max_search_classes` (default 16 384) and the reference solver found no assignment for it (the message gives the class count and the cap) | raise `max_search_classes` (the search costs about 10 CPU ms per class at the default node budget, measured on pin lattices), or split the model |

Neighbouring cases that are not refusals: a component above `max_component_classes` (512) is
first given to the reference solver and its answer is kept; when the reference has none, the
search runs. A search that runs out of nodes after finding a feasible assignment returns that
assignment (polished, not proven optimal; see `DESIGN.md`).

Other `Infeasible` reasons (proven conflicts: `a row cannot be met ...`, `two rows cannot hold
together ...`, `no integer assignment satisfies the rows of this component`, `hard count outside
its range`, ...) carry no code: they are properties of the input.
