//! The global [`MeshingProblem`]: every constraint contributed by intent, schemes, the model
//! (decks) and the driver, each with its origin, before anything is solved or generated.

use crate::caps::Caps;
use crate::error::{Result, SchemeError};
use crate::firm::{Firm, Firmness};
use crate::intent::{BoundaryLayerIntent, Params, SchemeName};
use crate::target::{GroupId, Target};
use crate::vertex::{VertexRule, VertexType};
use serde::{Deserialize, Serialize};
use sm_core::{EntityId, Transform};
use sm_topo_api::CornerKey;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Identifier of a constraint within one problem (dense, in contribution order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ConstraintId(pub u32);

/// Who contributed a constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Origin {
    /// The user's intent.
    Intent,
    /// The sizing layer (interval goals from sizes).
    Sizing,
    /// A scheme, while planning `target`.
    Scheme {
        /// The scheme.
        scheme: SchemeName,
        /// The target it was planning.
        target: Target,
    },
    /// A scheme's count preference ([`IntervalSink::prefer`]): a goal that replaces the other
    /// goals of its class without being a soft count. A solver that does not know this origin
    /// treats the record as a plain goal.
    Preference {
        /// The scheme.
        scheme: SchemeName,
        /// The target it was planning.
        target: Target,
    },
    /// A deck boundary of the model (`sm-model-api`).
    Deck {
        /// The boundary record.
        boundary: EntityId,
    },
    /// A decomposition piece shape hint (`PieceShape`).
    Piece {
        /// The piece.
        piece: EntityId,
    },
    /// The driver (copy closure, defaults).
    Driver,
    /// Level layers: the count the closure of the layer heights decided for an edge, asked by `asked_by`.
    Levels {
        /// The piece (least id) whose columns hold the height the count comes from.
        asked_by: Target,
    },
}

/// Relation of a [`IntervalConstraint::Linear`] row to its right-hand side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum Rel {
    /// `sum == rhs`.
    Eq,
    /// `sum <= rhs`.
    Le,
    /// `sum >= rhs`.
    Ge,
}

/// An interval constraint over curve interval counts (the IIA system).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub enum IntervalConstraint {
    /// The count of `edge` is `count` (hard: never changed; soft/default: a preferred value).
    Fixed {
        /// The edge.
        edge: EntityId,
        /// The count.
        count: u32,
        /// Firmness.
        firmness: Firmness,
    },
    /// A real-valued goal (from sizing: `length / size`); the solver stays close to it.
    Goal {
        /// The edge.
        edge: EntityId,
        /// The goal (> 0).
        goal: f64,
    },
    /// Bounds on the count of `edge`.
    Range {
        /// The edge.
        edge: EntityId,
        /// Minimum (>= 1).
        min: u32,
        /// Maximum, if any.
        max: Option<u32>,
    },
    /// `sum(coefficient * count(edge)) rel rhs`. Opposite map sides, submap direction sums,
    /// sweep layer sums and many-to-one path sums are all rows of this form. An edge may be
    /// listed more than once; coefficients add.
    Linear {
        /// `(edge, coefficient)` terms.
        terms: Vec<(EntityId, i32)>,
        /// Relation to `rhs`.
        rel: Rel,
        /// Right-hand side.
        rhs: i64,
    },
    /// `sum(edges)` is even (quad meshing of a loop: pave, qtri base).
    EvenSum {
        /// The edges (with multiplicity).
        edges: Vec<EntityId>,
    },
}

impl IntervalConstraint {
    /// `sum(lhs) == sum(rhs)` as a [`IntervalConstraint::Linear`] row (an edge on both sides
    /// cancels; terms are sorted).
    pub fn sum_equal(lhs: &[EntityId], rhs: &[EntityId]) -> Self {
        let mut acc: BTreeMap<EntityId, i32> = BTreeMap::new();
        for e in lhs {
            *acc.entry(*e).or_insert(0) += 1;
        }
        for e in rhs {
            *acc.entry(*e).or_insert(0) -= 1;
        }
        IntervalConstraint::Linear { terms: acc.into_iter().filter(|x| x.1 != 0).collect(), rel: Rel::Eq, rhs: 0 }
    }

    /// Canonical form: `Linear` terms sorted by edge with repeated edges merged (coefficients
    /// add; zero terms dropped), `EvenSum` edges sorted (multiplicity kept).
    pub fn canonicalize(&mut self) {
        match self {
            IntervalConstraint::Linear { terms, .. } => {
                let mut acc: BTreeMap<EntityId, i64> = BTreeMap::new();
                for (e, c) in terms.iter() {
                    *acc.entry(*e).or_insert(0) += i64::from(*c);
                }
                *terms = acc
                    .into_iter()
                    .filter(|x| x.1 != 0)
                    .map(|(e, c)| (e, c.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32))
                    .collect();
            }
            IntervalConstraint::EvenSum { edges } => edges.sort_unstable(),
            _ => {}
        }
    }

    /// Check a user row (W0f gaps 2, `MeshIntent::intervals`): every edge is a `TopoEdge` or
    /// `PartitionEdge`; `Fixed` counts and `Range` minimums are at least 1 and a maximum is not
    /// below its minimum; a `Goal` is finite and positive; a `Linear` row has at least one term,
    /// no zero coefficient and a right-hand side within `±2^53`; an `EvenSum` lists an edge.
    pub fn check(&self) -> Result<()> {
        let bad = |m: String| Err(SchemeError::Input(format!("interval row: {m}")));
        if let Some(e) =
            self.edges().into_iter().find(|e| !matches!(e.kind(), sm_core::EntityKind::TopoEdge | sm_core::EntityKind::PartitionEdge))
        {
            return bad(format!("{e} is not an edge"));
        }
        match self {
            IntervalConstraint::Fixed { count: 0, .. } => bad("a fixed count must be >= 1".into()),
            IntervalConstraint::Goal { goal, .. } if !(goal.is_finite() && *goal > 0.0) => bad("a goal must be positive and finite".into()),
            IntervalConstraint::Range { min, max, .. } if *min == 0 || max.is_some_and(|m| m < *min) => {
                bad("a range needs 1 <= min <= max".into())
            }
            IntervalConstraint::Linear { terms, rhs, .. } => {
                if terms.is_empty() {
                    bad("a linear row needs a term".into())
                } else if terms.iter().any(|t| t.1 == 0) {
                    bad("a linear row has a zero coefficient".into())
                } else if rhs.unsigned_abs() > 1 << 53 {
                    bad("the right-hand side is out of range".into())
                } else {
                    Ok(())
                }
            }
            IntervalConstraint::EvenSum { edges } if edges.is_empty() => bad("an even-sum row needs an edge".into()),
            _ => Ok(()),
        }
    }

    /// The edges the constraint mentions, sorted and unique.
    pub fn edges(&self) -> Vec<EntityId> {
        let mut v: Vec<EntityId> = match self {
            IntervalConstraint::Fixed { edge, .. } | IntervalConstraint::Goal { edge, .. } | IntervalConstraint::Range { edge, .. } => {
                vec![*edge]
            }
            IntervalConstraint::Linear { terms, .. } => terms.iter().map(|t| t.0).collect(),
            IntervalConstraint::EvenSum { edges } => edges.clone(),
        };
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// What a parent requires of a child entity's scheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Need {
    /// The child's scheme is one of these names (sorted). For the rare "exactly this
    /// algorithm" case; prefer [`Need::Caps`].
    Schemes(Vec<SchemeName>),
    /// The child's scheme has all of these capabilities (`copy` inherits through its source).
    Caps(Caps),
    /// The child's scheme has none of these capabilities.
    Forbid(Caps),
}

/// A requirement imposed on a lower-dimensional entity by a parent scheme (map volume forces
/// quad/structured surfaces; sweep forces the same on linking faces) or by the model (decks
/// forbid boundary layers).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Imposition {
    /// The constrained entity.
    pub child: Target,
    /// What is required.
    pub need: Need,
    /// A `Hard` imposition makes a hard intent that contradicts it an
    /// `ImpositionConflict`; a `Soft` or `Default` one just overrides soft intents too.
    pub firmness: Firmness,
    /// The imposing parent.
    pub by: Target,
}

/// A parent declares that it writes a lower-dimensional child itself (the target of a
/// many-to-one sweep, the linking faces when a sweep wants them). A claimed child is not
/// resolved or generated on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    /// The claimed child.
    pub child: Target,
    /// The claiming parent.
    pub by: Target,
}

/// The role an entity plays for a parent scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Role {
    /// Source face of a sweep (any surface scheme; meshed first).
    SweepSource {
        /// The sweeping piece.
        volume: Target,
    },
    /// Target face of a sweep (meshed by copying the source, or claimed).
    SweepTarget {
        /// The sweeping piece.
        volume: Target,
    },
    /// Linking face of a sweep (map/submap; one direction is the sweep direction).
    SweepLinking {
        /// The sweeping piece.
        volume: Target,
    },
}

/// Why a copy constraint exists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CopyReason {
    /// A translation/rotation deck pair: the B face must carry exactly `g(mesh of A)`.
    Deck {
        /// The deck boundary record.
        boundary: EntityId,
    },
    /// The target face of a sweep.
    SweepTarget {
        /// The sweeping piece.
        volume: Target,
    },
    /// A user copy / mirror scheme.
    User,
    /// Implied by a copy of a parent entity (edges of copied faces).
    Closure {
        /// The copied parent constraint.
        parent: ConstraintId,
    },
    /// A member of a volume class (instancing, `InstanceMode::Detect`): the volume itself, and the
    /// free faces and edges of its boundary that the class carries with it.
    Instance {
        /// The class, numbered in the order of its roots.
        class: u32,
    },
}

/// The mesh of `target` is the image of the mesh of `source` under `transform`, with nodes
/// mapped through the vertex correspondence (edges follow from vertices). Copy constraints are
/// **edges of an equivalence relation**: the driver groups them into classes and meshes each
/// class from one root, so the direction written here is only the direction of `transform`.
///
/// `#[non_exhaustive]` (W0g r3): build it with [`CopyConstraint::new`] (+
/// [`CopyConstraint::with_vertex_map`]). It is persisted in `Plan.problem.copies`, so any field
/// added later is `#[serde(default)]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CopyConstraint {
    /// Source entity.
    pub source: Target,
    /// Target entity.
    pub target: Target,
    /// Placement of the copy (may be improper: mirror).
    pub transform: Transform,
    /// Vertex correspondence `(source vertex, target vertex)`, sorted by source. Empty: derive
    /// it geometrically from `transform` (within the model tolerance).
    pub vertex_map: Vec<(EntityId, EntityId)>,
    /// Why.
    pub reason: CopyReason,
    /// How exact the placement is: [`CopyFit::Exact`] (the default, absent from the serialised
    /// form) or a gradual shift of near-coincident vertices ([`CopyFit::Morph`]).
    #[serde(default, skip_serializing_if = "CopyFit::is_exact")]
    pub fit: CopyFit,
}

/// How a copy places the target on the image of the source (face-sets design section 5).
///
/// An exact copy is the rigid image of the source: the vertices of the target are the images of
/// the source vertices within the model tolerance, and the copy is verified against that. A
/// [`CopyFit::Morph`] copy joins two caps whose cuts lie a small distance apart (the strap
/// frames of two grids of 1.220 and 1.221 cm): every node stays on the curves and faces of its
/// own entity, the boundary of the target is where its own edges put it, and the interior is
/// shifted gradually by the difference.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CopyFit {
    /// The target is the rigid image of the source.
    #[default]
    Exact,
    /// The target is the image of the source moved by at most `max_shift` at its matched vertices.
    /// Along a path of copies the members of a class are corrected against their own boundary,
    /// and the checks of a member are loosened by the sum of the `max_shift` on its path (and
    /// only by that).
    Morph {
        /// The largest distance between the image of a source vertex and its matched target
        /// vertex. Positive.
        max_shift: f64,
        /// Carried slits (face-sets design 2 and 5.2): `(slit edge, face it is carried into)`. A
        /// slit is an edge that one cap's face walks both ways (a bridge that cuts a frame strip
        /// open). The other cap has no such edge; its face carries the slit as a chain of mesh
        /// edges between the vertices that match the slit's ends, so that both caps mesh the same.
        /// Both directions are listed (the source's slits into the target face, the target's into
        /// the source face), ascending; empty (and absent from the serialised form) for a morph
        /// whose caps have the same topology.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        carried: Vec<(EntityId, EntityId)>,
    },
}

impl CopyFit {
    /// True for [`CopyFit::Exact`] (serde skips it).
    pub fn is_exact(&self) -> bool {
        matches!(self, CopyFit::Exact)
    }

    /// The `max_shift` of a morph, 0 for an exact copy.
    pub fn max_shift(&self) -> f64 {
        match self {
            CopyFit::Morph { max_shift, .. } => *max_shift,
            _ => 0.0,
        }
    }

    /// A morph of at most `max_shift` that carries no slit.
    pub fn morph(max_shift: f64) -> Self {
        CopyFit::Morph { max_shift, carried: Vec::new() }
    }

    /// This fit with the carried slits `carried` (sorted; see [`CopyFit::Morph`]). An exact fit
    /// stays exact: a slit is carried across a morph only.
    #[must_use]
    pub fn with_carried(self, mut carried: Vec<(EntityId, EntityId)>) -> Self {
        carried.sort_unstable();
        carried.dedup();
        match self {
            CopyFit::Morph { max_shift, .. } => CopyFit::Morph { max_shift, carried },
            other => other,
        }
    }

    /// The carried slits `(edge, face it is carried into)` of a morph, empty otherwise.
    pub fn carried(&self) -> &[(EntityId, EntityId)] {
        match self {
            CopyFit::Morph { carried, .. } => carried,
            _ => &[],
        }
    }
}

impl CopyConstraint {
    /// A copy of `source` onto `target` under `transform`, with an empty vertex map (derived
    /// geometrically from `transform`).
    pub fn new(source: Target, target: Target, transform: Transform, reason: CopyReason) -> Self {
        Self { source, target, transform, vertex_map: Vec::new(), reason, fit: CopyFit::Exact }
    }

    /// With the placement fit (see [`CopyFit`]).
    #[must_use]
    pub fn with_fit(mut self, fit: CopyFit) -> Self {
        self.fit = fit;
        self
    }

    /// With an explicit vertex correspondence `(source vertex, target vertex)`; it is sorted by
    /// source here.
    #[must_use]
    pub fn with_vertex_map(mut self, mut vertex_map: Vec<(EntityId, EntityId)>) -> Self {
        vertex_map.sort_unstable();
        self.vertex_map = vertex_map;
        self
    }
}

/// A target edge and its source chain: the edge of the coarse face as the sequence of edges of
/// the finer partition that make it up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EdgeChain {
    /// The target edge.
    pub target: EntityId,
    /// `(source edge, same sense as the target edge)`, from the target edge's start to its end.
    pub sources: Vec<(EntityId, bool)>,
}

impl EdgeChain {
    /// The chain `sources` of the target edge `target`.
    pub fn new(target: EntityId, sources: Vec<(EntityId, bool)>) -> Self {
        Self { target, sources }
    }
}

/// The face `target` is assembled from the images, under `transform`, of the faces `sources`,
/// which partition it: a copy from a finer partition of one region onto the coarser one (a
/// swept volume whose caps are partitioned differently). A coarse cap of several faces is one
/// `SetCopy` per coarse face. It is **not** an edge of the 1-to-1 copy relation: it is a directed
/// producer (the target is the root of its class). Persisted in [`MeshingProblem::set_copies`];
/// build it with [`SetCopy::new`] and the `with_*` methods, check it with [`SetCopy::check_shape`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SetCopy {
    /// Source faces (the finer partition of `target`), ascending, at least two.
    pub sources: Vec<EntityId>,
    /// The target face.
    pub target: EntityId,
    /// Placement (the sweep transform of the pair; may be improper).
    pub transform: Transform,
    /// `(source vertex, target vertex)` for the source vertices that land on a target vertex, ascending.
    pub vertex_map: Vec<(EntityId, EntityId)>,
    /// Each edge of `target` as the chain of source edges it is made of, ascending by target edge,
    /// every target edge once (a 1-to-1 edge is a chain of length 1).
    pub chains: Vec<EdgeChain>,
    /// Source edges and vertices strictly inside `target` (the cuts of the finer side), ascending.
    pub inner: Vec<EntityId>,
    /// Why.
    pub reason: CopyReason,
}

impl SetCopy {
    /// A set copy of `sources` onto `target` under `transform`; `sources` is sorted here.
    pub fn new(mut sources: Vec<EntityId>, target: EntityId, transform: Transform, reason: CopyReason) -> Self {
        sources.sort_unstable();
        Self { sources, target, transform, vertex_map: Vec::new(), chains: Vec::new(), inner: Vec::new(), reason }
    }

    /// With the vertex correspondence (sorted here).
    #[must_use]
    pub fn with_vertex_map(mut self, mut vertex_map: Vec<(EntityId, EntityId)>) -> Self {
        vertex_map.sort_unstable();
        self.vertex_map = vertex_map;
        self
    }

    /// With the edge chains (sorted by target edge here).
    #[must_use]
    pub fn with_chains(mut self, mut chains: Vec<EdgeChain>) -> Self {
        chains.sort_unstable_by_key(|c| c.target);
        self.chains = chains;
        self
    }

    /// With the entities strictly inside the target (sorted here).
    #[must_use]
    pub fn with_inner(mut self, mut inner: Vec<EntityId>) -> Self {
        inner.sort_unstable();
        self.inner = inner;
        self
    }

    /// Check the shape contract that needs no geometry: at least two distinct ascending sources
    /// that are faces, a face target that is not a source, ascending lists, every chain
    /// non-empty with edge entities, no chain edge twice, inner entities that are edges or
    /// vertices and not otherwise listed. The first violation, as text.
    ///
    /// # Errors
    /// The first violated rule.
    pub fn check_shape(&self) -> std::result::Result<(), String> {
        use sm_core::EntityKind as K;
        let strictly_ascending = |v: &[EntityId]| v.windows(2).all(|w| w[0] < w[1]);
        if self.sources.len() < 2 {
            return Err(format!("a set copy needs at least two sources, got {}", self.sources.len()));
        }
        if !strictly_ascending(&self.sources) {
            return Err("sources are not strictly ascending".into());
        }
        if self.target.kind() != K::TopoFace || self.sources.iter().any(|s| s.kind() != K::TopoFace) {
            return Err("sources and target must be topology faces".into());
        }
        if self.sources.contains(&self.target) {
            return Err("the target is one of the sources".into());
        }
        if !self.vertex_map.windows(2).all(|w| w[0] < w[1]) {
            return Err("vertex_map is not strictly ascending".into());
        }
        if self.vertex_map.iter().any(|(a, b)| a.kind() != K::TopoVertex || b.kind() != K::TopoVertex) {
            return Err("vertex_map must pair topology vertices".into());
        }
        if !self.chains.windows(2).all(|w| w[0].target < w[1].target) {
            return Err("chains are not strictly ascending by target edge".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for c in &self.chains {
            if c.target.kind() != K::TopoEdge {
                return Err(format!("chain target {:?} is not an edge", c.target));
            }
            if c.sources.is_empty() {
                return Err(format!("the chain of {:?} is empty", c.target));
            }
            for (e, _) in &c.sources {
                if e.kind() != K::TopoEdge {
                    return Err(format!("chain source {e:?} is not an edge"));
                }
                if !seen.insert(*e) {
                    return Err(format!("source edge {e:?} is in two chains or twice in one"));
                }
            }
        }
        if !strictly_ascending(&self.inner) {
            return Err("inner is not strictly ascending".into());
        }
        if let Some(i) = self.inner.iter().find(|i| !matches!(i.kind(), K::TopoEdge | K::TopoVertex) || seen.contains(i)) {
            return Err(format!("inner entity {i:?} is not an edge or vertex, or is also in a chain"));
        }
        Ok(())
    }
}

/// Other (non-interval) constraints on the generated mesh. `#[non_exhaustive]` (W0f) so later
/// constraints (curve boundary layers, ...) are not breaking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum MeshConstraint {
    /// Nodes of the face must stay on the plane `n . x = offset` (mirror deck faces; a
    /// smoothing constraint).
    PlaneLock {
        /// The face.
        face: EntityId,
        /// Unit normal.
        normal: sm_core::Vector3,
        /// Offset.
        offset: f64,
    },
    /// `before` must be generated before `after` (beyond the dimension order).
    Precedes {
        /// First.
        before: Target,
        /// Second.
        after: Target,
    },
    /// The members are generated and committed together, all-or-nothing.
    Atomic {
        /// The group.
        group: GroupId,
        /// The member targets (sorted).
        members: Vec<Target>,
    },
    /// A boundary layer grows from `face` into `volume`. Only a volume scheme with
    /// [`Caps::BOUNDARY_LAYER`] may honour it; deck faces refuse it.
    BoundaryLayer {
        /// The face.
        face: EntityId,
        /// The volume (or group) the layer grows into.
        volume: Target,
        /// The layer specification.
        spec: BoundaryLayerIntent,
    },
}

/// One contributed item with its id and origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record<T> {
    /// Dense id (contribution order, which the driver makes deterministic).
    pub id: ConstraintId,
    /// Who contributed it.
    pub origin: Origin,
    /// The constraint.
    pub item: T,
}

/// How a target's scheme was chosen. `#[non_exhaustive]` (W0f) so later selection kinds (a
/// seeded selection, ...) are not breaking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Selection {
    /// Requested in the intent (`rank` is the position in `[scheme, fallbacks...]`).
    Intent {
        /// Position in the chain.
        rank: u32,
    },
    /// A registry fallback of the last intent choice.
    Registry {
        /// Position in the fallback list.
        rank: u32,
    },
    /// From a decomposition piece shape hint.
    PieceShape,
    /// Best-scoring scheme among those that satisfy the impositions.
    Imposed {
        /// The winning score.
        score: u32,
    },
    /// Automatic selection with its applicability score.
    Auto {
        /// The winning score.
        score: u32,
    },
    /// The target is a member of a copy class (deck, sweep target, user copy).
    Copy {
        /// Index into [`crate::Plan::copies`].
        class: u32,
    },
    /// The target is assembled by a set copy ([`SetCopy`]): the face from its sources, or an edge
    /// from the chain of its source edges. It never gets a scheme of its own.
    Assembled {
        /// The set copy.
        set: ConstraintId,
    },
    /// The target is written by a parent scheme.
    Claimed {
        /// The claiming parent.
        by: Target,
    },
}

/// The resolved scheme of one target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetPlan {
    /// The target.
    pub target: Target,
    /// The scheme name ([`SchemeName::COPY`] for copies; the claimer's scheme for claimed
    /// targets).
    pub scheme: SchemeName,
    /// Its parameters.
    pub params: Params,
    /// Scheme-private data stored in the requirements phase ([`Requirements::set_data`]) and
    /// read back in the interval and generation phases.
    pub data: Params,
    /// What the target's mesh provides (`copy` resolved through its class root).
    pub caps: Caps,
    /// How it was chosen.
    pub selection: Selection,
    /// Why the winner applies (its [`crate::Applicability`] reason).
    pub reason: String,
}

/// A lazily built lookup table that never takes part in equality or serialization.
#[derive(Debug, Default)]
pub(crate) struct Lazy<T>(pub(crate) OnceLock<T>);

impl<T> Clone for Lazy<T> {
    fn clone(&self) -> Self {
        Lazy(OnceLock::new())
    }
}

impl<T> PartialEq for Lazy<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Debug, Default)]
pub(crate) struct ProblemIndex {
    copy_into: BTreeMap<Target, usize>,
    roles: BTreeMap<Target, Vec<usize>>,
    claims: BTreeMap<Target, usize>,
    targets: Vec<Target>,
}

/// Every contribution, by kind. Each list is in contribution order (= id order within the
/// list); ids are unique across lists.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct MeshingProblem {
    /// Resolved scheme per target, sorted by target.
    pub targets: Vec<TargetPlan>,
    /// Topology vertices of the meshed region (one node each), ascending.
    pub vertices: Vec<EntityId>,
    /// Child impositions.
    pub impositions: Vec<Record<Imposition>>,
    /// Claims.
    pub claims: Vec<Record<Claim>>,
    /// Roles.
    pub roles: Vec<Record<(Target, Role)>>,
    /// Copy constraints.
    pub copies: Vec<Record<CopyConstraint>>,
    /// Set copies (assembled faces); absent from the serialized problem when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set_copies: Vec<Record<SetCopy>>,
    /// Corner rules per face.
    pub vertex_rules: Vec<Record<(EntityId, VertexRule)>>,
    /// Vertex-type requests per corner.
    pub vertex_types: Vec<Record<(CornerKey, Firm<VertexType>)>>,
    /// Interval constraints.
    pub intervals: Vec<Record<IntervalConstraint>>,
    /// Other constraints.
    pub constraints: Vec<Record<MeshConstraint>>,
    #[serde(default)]
    next: u32,
    #[serde(skip)]
    pub(crate) index: Lazy<ProblemIndex>,
}

impl MeshingProblem {
    fn next_id(&mut self) -> ConstraintId {
        let id = ConstraintId(self.next);
        self.next += 1;
        self.index = Lazy::default();
        id
    }

    fn idx(&self) -> &ProblemIndex {
        self.index.0.get_or_init(|| {
            let mut ix = ProblemIndex::default();
            for (i, c) in self.copies.iter().enumerate() {
                ix.copy_into.entry(c.item.target).or_insert(i);
            }
            for (i, r) in self.roles.iter().enumerate() {
                ix.roles.entry(r.item.0).or_default().push(i);
            }
            for (i, c) in self.claims.iter().enumerate() {
                ix.claims.entry(c.item.child).or_insert(i);
            }
            ix.targets = self.targets.iter().map(|t| t.target).collect();
            ix
        })
    }

    /// The plan row of `target` (the `targets` table is sorted).
    pub fn target(&self, t: Target) -> Option<&TargetPlan> {
        self.targets.binary_search_by(|p| p.target.cmp(&t)).ok().map(|i| &self.targets[i])
    }

    /// The set copy with constraint id `id` (the list is in id order).
    pub fn set_copy(&self, id: ConstraintId) -> Option<&Record<SetCopy>> {
        self.set_copies.binary_search_by(|r| r.id.cmp(&id)).ok().map(|i| &self.set_copies[i])
    }

    /// The first copy constraint whose target is `t`.
    pub fn copy_into(&self, t: Target) -> Option<&Record<CopyConstraint>> {
        self.idx().copy_into.get(&t).map(|&i| &self.copies[i])
    }

    /// The roles of `t`, in contribution order.
    pub fn roles_of(&self, t: Target) -> impl Iterator<Item = Role> + '_ {
        self.idx().roles.get(&t).into_iter().flatten().map(move |&i| self.roles[i].item.1)
    }

    /// The first claim on `child`.
    pub fn claim_of(&self, child: Target) -> Option<&Record<Claim>> {
        self.idx().claims.get(&child).map(|&i| &self.claims[i])
    }

    /// Who contributed constraint `id`, whatever its kind.
    pub fn record_origin(&self, id: ConstraintId) -> Option<&Origin> {
        fn find<T>(v: &[Record<T>], id: ConstraintId) -> Option<&Origin> {
            v.binary_search_by(|r| r.id.cmp(&id)).ok().map(|i| &v[i].origin)
        }
        find(&self.impositions, id)
            .or_else(|| find(&self.claims, id))
            .or_else(|| find(&self.roles, id))
            .or_else(|| find(&self.copies, id))
            .or_else(|| find(&self.set_copies, id))
            .or_else(|| find(&self.vertex_rules, id))
            .or_else(|| find(&self.vertex_types, id))
            .or_else(|| find(&self.intervals, id))
            .or_else(|| find(&self.constraints, id))
    }

    /// The target ids of the plan table, sorted.
    pub fn planned_targets(&self) -> &[Target] {
        &self.idx().targets
    }

    pub(crate) fn push_interval(&mut self, origin: Origin, c: IntervalConstraint) -> ConstraintId {
        let id = self.next_id();
        self.intervals.push(Record { id, origin, item: c });
        id
    }

    pub(crate) fn push_copy(&mut self, origin: Origin, c: CopyConstraint) -> ConstraintId {
        let id = self.next_id();
        self.copies.push(Record { id, origin, item: c });
        id
    }

    pub(crate) fn push_set_copy(&mut self, origin: Origin, c: SetCopy) -> ConstraintId {
        let id = self.next_id();
        self.set_copies.push(Record { id, origin, item: c });
        id
    }

    /// The copy table lengths and the id counter, to undo copy constraints pushed since.
    pub(crate) fn copies_mark(&self) -> (usize, usize, u32) {
        (self.copies.len(), self.set_copies.len(), self.next)
    }

    /// Drop the copy constraints pushed since `mark` (only copies and set copies may have been pushed).
    pub(crate) fn rewind_copies(&mut self, mark: (usize, usize, u32)) {
        self.copies.truncate(mark.0);
        self.set_copies.truncate(mark.1);
        self.next = mark.2;
        self.index = Lazy::default();
    }

    pub(crate) fn push_constraint(&mut self, origin: Origin, c: MeshConstraint) -> ConstraintId {
        let id = self.next_id();
        self.constraints.push(Record { id, origin, item: c });
        id
    }

    pub(crate) fn push_imposition(&mut self, origin: Origin, c: Imposition) -> ConstraintId {
        let id = self.next_id();
        self.impositions.push(Record { id, origin, item: c });
        id
    }

    pub(crate) fn push_claim(&mut self, origin: Origin, c: Claim) -> ConstraintId {
        let id = self.next_id();
        self.claims.push(Record { id, origin, item: c });
        id
    }

    pub(crate) fn push_role(&mut self, origin: Origin, t: Target, r: Role) -> ConstraintId {
        let id = self.next_id();
        self.roles.push(Record { id, origin, item: (t, r) });
        id
    }

    pub(crate) fn push_vertex_rule(&mut self, origin: Origin, face: EntityId, r: VertexRule) -> ConstraintId {
        let id = self.next_id();
        self.vertex_rules.push(Record { id, origin, item: (face, r) });
        id
    }

    pub(crate) fn push_vertex_type(&mut self, origin: Origin, c: CornerKey, t: Firm<VertexType>) -> ConstraintId {
        let id = self.next_id();
        self.vertex_types.push(Record { id, origin, item: (c, t) });
        id
    }

    pub(crate) fn invalidate(&mut self) {
        self.index = Lazy::default();
    }
}

/// What a requirement may be about: the strict sub-entities of the requesting target and the
/// targets that are already resolved. Built by the driver.
pub(crate) struct Scope<'a> {
    pub(crate) children: BTreeSet<Target>,
    pub(crate) resolved: &'a BTreeMap<Target, TargetPlan>,
    /// Is the target part of the meshed region?
    pub(crate) in_region: &'a dyn Fn(Target) -> bool,
    /// `within(parent, child)`: is `child` a strict sub-entity of `parent`?
    pub(crate) within: &'a dyn Fn(Target, Target) -> bool,
}

/// The id returned for a requirement that was refused (the error surfaces when the scheme's
/// `requirements` returns).
pub const REFUSED: ConstraintId = ConstraintId(u32::MAX);

/// The writer a scheme gets in the requirements phase. Every item is recorded with the
/// scheme and target as its origin, and every child must be a strict sub-entity of the
/// planned target (or of a group member) that is not resolved yet; otherwise the call is
/// refused with [`REFUSED`] and the scheme's `requirements` fails with
/// [`SchemeError::BadRequirement`].
pub struct Requirements<'a> {
    pub(crate) problem: &'a mut MeshingProblem,
    pub(crate) origin: Origin,
    pub(crate) target: Target,
    pub(crate) scope: &'a Scope<'a>,
    pub(crate) error: Option<SchemeError>,
    pub(crate) data: Option<Params>,
}

impl<'a> Requirements<'a> {
    pub(crate) fn new(problem: &'a mut MeshingProblem, scheme: &SchemeName, target: Target, scope: &'a Scope<'a>) -> Self {
        Self { problem, origin: Origin::Scheme { scheme: scheme.clone(), target }, target, scope, error: None, data: None }
    }

    /// Finish: the first refused requirement as an error, else the stored private data.
    pub(crate) fn finish(self) -> Result<Option<Params>> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(self.data),
        }
    }

    fn fail(&mut self, child: Target, reason: &str) {
        if self.error.is_none() {
            self.error = Some(SchemeError::BadRequirement { by: self.target, child, reason: reason.to_owned() });
        }
    }

    fn child_ok(&mut self, child: Target, unresolved: bool) -> bool {
        if self.error.is_some() {
            return false;
        }
        if !self.scope.children.contains(&child) {
            self.fail(child, "not a strict sub-entity of the requesting target inside the meshed region");
            return false;
        }
        if unresolved && self.scope.resolved.contains_key(&child) {
            self.fail(child, "already resolved");
            return false;
        }
        true
    }

    fn face_ok(&mut self, face: EntityId) -> bool {
        let t = Target::Surface(face);
        if t == self.target {
            return self.error.is_none();
        }
        self.child_ok(t, true)
    }

    /// Require that the scheme of `child` is one of `allowed` (hard). Prefer
    /// [`Requirements::require_caps`].
    pub fn impose(&mut self, child: Target, allowed: &[&str]) -> ConstraintId {
        if !self.child_ok(child, true) {
            return REFUSED;
        }
        let mut names: Vec<SchemeName> = allowed.iter().map(|s| SchemeName::new(s)).collect();
        names.sort();
        names.dedup();
        let by = self.target;
        self.problem.push_imposition(self.origin.clone(), Imposition { child, need: Need::Schemes(names), firmness: Firmness::Hard, by })
    }

    /// Require that the scheme of `child` provides all of `caps` (`copy` inherits through its
    /// class root).
    pub fn require_caps(&mut self, child: Target, caps: Caps, firmness: Firmness) -> ConstraintId {
        if !self.child_ok(child, true) {
            return REFUSED;
        }
        let by = self.target;
        self.problem.push_imposition(self.origin.clone(), Imposition { child, need: Need::Caps(caps), firmness, by })
    }

    /// Forbid every capability in `caps` on `child` (hard).
    pub fn forbid(&mut self, child: Target, caps: Caps) -> ConstraintId {
        if !self.child_ok(child, true) {
            return REFUSED;
        }
        let by = self.target;
        self.problem.push_imposition(self.origin.clone(), Imposition { child, need: Need::Forbid(caps), firmness: Firmness::Hard, by })
    }

    /// Declare that this target writes `child` itself (many-to-one sweep target, linking
    /// faces). The child gets no scheme of its own.
    pub fn claim(&mut self, child: Target) -> ConstraintId {
        if !self.child_ok(child, true) {
            return REFUSED;
        }
        let by = self.target;
        self.problem.push_claim(self.origin.clone(), Claim { child, by })
    }

    /// Give `child` a role (sweep source/target/linking).
    pub fn role(&mut self, child: Target, role: Role) -> ConstraintId {
        if !self.child_ok(child, false) {
            return REFUSED;
        }
        self.problem.push_role(self.origin.clone(), child, role)
    }

    /// Relate `target` to `source` as copies (an edge of a copy class). Both must be strict
    /// sub-entities of the requesting target, and `target` must not be resolved yet.
    pub fn copy(&mut self, c: CopyConstraint) -> ConstraintId {
        if !(self.child_ok(c.source, false) && self.child_ok(c.target, true)) {
            return REFUSED;
        }
        self.problem.push_copy(self.origin.clone(), c)
    }

    /// Assemble the face `c.target` from the faces `c.sources` (a finer partition of it). Every
    /// source must be a sub-entity of the requesting target, `c.target` one that is not resolved
    /// yet, and `c` must pass [`SetCopy::check_shape`].
    pub fn copy_set(&mut self, c: SetCopy) -> ConstraintId {
        let (t, ts) = (Target::Surface(c.target), c.sources.iter().map(|s| Target::Surface(*s)).collect::<Vec<_>>());
        if !(ts.iter().all(|s| self.child_ok(*s, false)) && self.child_ok(t, true)) {
            return REFUSED;
        }
        if let Err(why) = c.check_shape() {
            self.fail(t, &format!("set copy: {why}"));
            return REFUSED;
        }
        self.problem.push_set_copy(self.origin.clone(), c)
    }

    /// Require a corner rule on `face` (map: 4 ends; submap: sum 4; ...). `face` is the
    /// planned face itself or a face of the planned volume.
    pub fn vertex_rule(&mut self, face: EntityId, rule: VertexRule) -> ConstraintId {
        if !self.face_ok(face) {
            return REFUSED;
        }
        self.problem.push_vertex_rule(self.origin.clone(), face, rule)
    }

    /// Request a vertex type on one corner.
    pub fn vertex_type(&mut self, corner: CornerKey, t: Firm<VertexType>) -> ConstraintId {
        if !self.face_ok(corner.face) {
            return REFUSED;
        }
        self.problem.push_vertex_type(self.origin.clone(), corner, t)
    }

    /// Add another mesh constraint (precedence, plane lock, boundary layer). Faces and targets
    /// named by it must be sub-entities of the requesting target; atomic groups are the
    /// driver's.
    pub fn constraint(&mut self, c: MeshConstraint) -> ConstraintId {
        let ok = match &c {
            MeshConstraint::PlaneLock { face, .. } | MeshConstraint::BoundaryLayer { face, .. } => self.face_ok(*face),
            MeshConstraint::Precedes { before, after } => {
                let (b, a) = (*before, *after);
                self.child_ok(b, false) && self.child_ok(a, false)
            }
            MeshConstraint::Atomic { .. } => {
                let t = self.target;
                self.fail(t, "atomic groups come from the intent");
                false
            }
        };
        if !ok {
            return REFUSED;
        }
        self.problem.push_constraint(self.origin.clone(), c)
    }

    /// Declare that this target's generation reads the patch of `other`, a target that is not
    /// one of its sub-entities (a curve scheme reading a sibling curve's patch: curve `copy` by
    /// percent or auto, PARITY C). Records a scheme-origin
    /// `MeshConstraint::Precedes { before: other, after: self }`, so `other` is generated in an
    /// earlier wave and `GenCtx::patches.get(other)` is guaranteed to be present when this
    /// target generates.
    ///
    /// Refused (with [`REFUSED`], the error surfacing when `requirements` returns) if `other`
    /// is not a target of the meshed region, is the requester itself, one of its ancestors
    /// (a target the requester is a sub-entity of), or one of the children it claimed (it
    /// writes them). A dependency cycle through such a read is found when the plan is
    /// scheduled and reported as [`crate::Infeasible`] blaming the reading `(target, scheme)`,
    /// so the driver rejects that scheme and re-plans with a fallback.
    pub fn reads(&mut self, other: Target) -> ConstraintId {
        if self.error.is_some() {
            return REFUSED;
        }
        let me = self.target;
        let why = if !(self.scope.in_region)(other) {
            Some("not a target of the meshed region")
        } else if other == me {
            Some("a target cannot read itself")
        } else if (self.scope.within)(other, me) {
            Some("an ancestor is generated after its sub-entities")
        } else if self.problem.claims.iter().any(|c| c.item.by == me && c.item.child == other) {
            Some("a claimed child is written by the requester itself")
        } else {
            None
        };
        if let Some(reason) = why {
            self.fail(other, reason);
            return REFUSED;
        }
        self.problem.push_constraint(self.origin.clone(), MeshConstraint::Precedes { before: other, after: me })
    }

    /// Store scheme-private data for this target. It is kept in
    /// [`TargetPlan::data`] and read back by the interval and generation phases, so a scheme
    /// does not recompute its analysis in every phase.
    pub fn set_data(&mut self, data: Params) {
        self.data = Some(data);
    }
}

/// The writer a scheme gets in the interval phase (after corners and roles are solved).
pub struct IntervalSink<'a> {
    pub(crate) problem: &'a mut MeshingProblem,
    pub(crate) origin: Origin,
}

impl<'a> IntervalSink<'a> {
    pub(crate) fn new(problem: &'a mut MeshingProblem, scheme: &SchemeName, target: Target) -> Self {
        Self { problem, origin: Origin::Scheme { scheme: scheme.clone(), target } }
    }

    /// `sum(lhs) == sum(rhs)`.
    pub fn equal(&mut self, lhs: &[EntityId], rhs: &[EntityId]) -> ConstraintId {
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::sum_equal(lhs, rhs))
    }

    /// `sum(coefficient * count) rel rhs`.
    pub fn linear(&mut self, terms: &[(EntityId, i32)], rel: Rel, rhs: i64) -> ConstraintId {
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::Linear { terms: terms.to_vec(), rel, rhs })
    }

    /// `sum(edges)` is even.
    pub fn even(&mut self, edges: &[EntityId]) -> ConstraintId {
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::EvenSum { edges: edges.to_vec() })
    }

    /// Fix a count.
    pub fn fix(&mut self, edge: EntityId, count: u32, firmness: Firmness) -> ConstraintId {
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::Fixed { edge, count, firmness })
    }

    /// State a real-valued goal for the count of `edge` (for example `length / size`), without
    /// rounding it to an integer first. Emits [`IntervalConstraint::Goal`].
    ///
    /// A goal is a preference at the lowest firmness: the solver averages every goal on an
    /// equal-count class (the per-edge sizing goal, `Default` counts and goals from schemes)
    /// and rounds the mean once, so a goal never overrides anything. A soft count on the class
    /// replaces the mean, and a hard count replaces both; ranges and linear rows still bind
    /// the rounded value. Prefer this to `fix(.., Firmness::Soft)` when a count is derived from
    /// sizes, because a soft count can override the user's own soft count. Scheme-emitted goals
    /// skip [`IntervalConstraint::check`]: pass a finite, positive value (the reference solver
    /// ignores any other; a debug build asserts).
    pub fn goal(&mut self, edge: EntityId, goal: f64) -> ConstraintId {
        debug_assert!(goal.is_finite() && goal > 0.0, "interval goal must be finite and positive, got {goal}");
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::Goal { edge, goal })
    }

    /// State the count `edge` should have, derived by the scheme from sizes (a bias or stretch
    /// scheme computing `n` from a first size and a growth ratio).
    ///
    /// Unlike [`goal`](Self::goal), which is averaged with the edge's sizing goal and `Default`
    /// counts, a preference **replaces** those goals on its equal-count class (several
    /// preferences average), and unlike `fix(.., Firmness::Soft)` it is not a soft count: a
    /// user's soft or hard count still wins, and ranges and linear rows still bind the rounded
    /// value. Pass a finite, positive value.
    pub fn prefer(&mut self, edge: EntityId, goal: f64) -> ConstraintId {
        debug_assert!(goal.is_finite() && goal > 0.0, "interval preference must be finite and positive, got {goal}");
        let origin = match &self.origin {
            Origin::Scheme { scheme, target } => Origin::Preference { scheme: scheme.clone(), target: *target },
            other => other.clone(),
        };
        self.problem.push_interval(origin, IntervalConstraint::Goal { edge, goal })
    }

    /// Bound a count.
    pub fn range(&mut self, edge: EntityId, min: u32, max: Option<u32>) -> ConstraintId {
        self.problem.push_interval(self.origin.clone(), IntervalConstraint::Range { edge, min, max })
    }
}
