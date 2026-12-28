/-
  A single plain record key, with any value domain α (including undef).
  Option.none represents a missing key. No external libraries required.
-/
namespace RecordWrite

structure Field (α : Type) where
  missing : Prop
  present : α → Prop

variable {α : Type}

def Admits (f : Field α) : Option α → Prop
  | none => f.missing
  | some v => f.present v

def join (a b : Field α) : Field α :=
  ⟨a.missing ∨ b.missing, fun v => a.present v ∨ b.present v⟩

theorem join_exact (a b : Field α) (v : Option α) :
    Admits (join a b) v ↔ Admits a v ∨ Admits b v := by
  cases v <;> exact Iff.rfl

-- The same nonempty witness on both slots establishes equality.
-- At a join a witness survives only when the live predecessors agree.
def common (a b : Option Nat) := if a = b then a else none

def Same (a b : Option Nat) := ∃ i, a = some i ∧ b = some i

theorem common_sound (a b c d : Option Nat)
    (h : Same (common a b) (common c d)) : Same a c ∧ Same b d := by
  obtain ⟨i, hi, hj⟩ := h
  unfold common at hi hj
  split at hi <;> split at hj <;> try contradiction
  subst_vars
  exact ⟨⟨i, rfl, rfl⟩, ⟨i, rfl, rfl⟩⟩

-- A possible origin on either incoming edge survives set union.
def Overlap (a b : Nat → Prop) := ∃ i, a i ∧ b i

theorem overlap_join (a b c d : Nat → Prop)
    (h : Overlap a c ∨ Overlap b d) :
    Overlap (fun i => a i ∨ b i) (fun i => c i ∨ d i) := by
  rcases h with ⟨i, ha, hc⟩ | ⟨i, hb, hd⟩
  · exact ⟨i, .inl ha, .inl hc⟩
  · exact ⟨i, .inr hb, .inr hd⟩

-- old and written may each describe many values. For delete the
-- written field admits only none. Location equality is concrete.
def transfer (overlap certain : Bool) (old written : Field α) :=
  if overlap then (if certain then written else join old written) else old

theorem write_sound (target observed : Nat) (overlap certain : Bool)
    (may : target = observed → overlap = true)
    (must : certain = true → target = observed)
    (old written : Field α) (before after : Option α)
    (h₁ : Admits old before) (h₂ : Admits written after) :
    Admits (transfer overlap certain old written)
      (if target = observed then after else before) := by
  unfold transfer
  by_cases eq : target = observed
  · rw [if_pos eq, if_pos (may eq)]
    split
    · exact h₂
    · exact (join_exact _ _ _).mpr (.inr h₂)
  · rw [if_neg eq]
    split
    · rw [if_neg (fun h => eq (must h))]
      exact (join_exact _ _ _).mpr (.inl h₁)
    · exact h₁


/- A path denotes a reference, not its containing slot. Keys are abstract
   identifiers. A link connects two prefixes, including every common suffix.
   A leaf write below a path does not replace that path's reference. -/
abbrev Path := List Nat
abbrev Locations := Path → Nat
abbrev Links := Path → Path → Prop

inductive Reach (e : Links) : Path → Path → Prop where
  | refl (p) : Reach e p p
  | edge {p q} (h : e p q) (tail : Path) : Reach e (p ++ tail) (q ++ tail)
  | symm {p q} : Reach e p q → Reach e q p
  | trans {p q r} : Reach e p q → Reach e q r → Reach e p r

structure Evidence where
  links : Links
  witness : Path → Option Nat

def Covers (a : Evidence) (ρ : Locations) :=
  (∀ p q, ρ p = ρ q → Reach a.links p q) ∧
  (∀ p q, Same (a.witness p) (a.witness q) → ρ p = ρ q)

-- Initially the roots and their tracked descendants are disjoint.
def initial (label : Path → Nat) : Evidence := ⟨fun _ _ => False, fun p => some (label p)⟩

theorem initial_sound (ρ label : Path → Nat)
    (fresh : ∀ p q, ρ p = ρ q → p = q)
    (unique : ∀ p q, label p = label q → p = q) :
    Covers (initial label) ρ := by
  constructor
  · intro p q h
    rw [fresh p q h]
    exact .refl _
  · rintro p q ⟨_, hp, hq⟩
    exact congrArg ρ (unique p q (Option.some.inj (hp.trans hq.symm)))

theorem lift_reach {e f : Links} (more : ∀ p q, e p q → f p q)
    {p q} (h : Reach e p q) : Reach f p q := by
  induction h with
  | refl _ => exact .refl _
  | edge h tail => exact .edge (more _ _ h) tail
  | symm _ ih => exact .symm ih
  | trans _ _ l r => exact .trans l r

-- Rebinding d to s redirects d and all of its descendants. This is the
-- fragment with unique containing slots. Shared referents are unrestricted.
def redirect (d s p : Path) :=
  if p.take d.length = d then s ++ p.drop d.length else p

def copy (a : Evidence) (d s : Path) : Evidence :=
  ⟨fun p q => a.links p q ∨ (p = d ∧ q = s), a.witness ∘ redirect d s⟩

theorem redirect_reachable (a : Evidence) (d s p : Path) :
    Reach (copy a d s).links p (redirect d s p) := by
  unfold redirect
  split
  · next h =>
    have step : Reach (copy a d s).links (d ++ p.drop d.length) (s ++ p.drop d.length) :=
      .edge (Or.inr ⟨rfl, rfl⟩) _
    have eq : d ++ p.drop d.length = p := by
      conv => lhs; lhs; rw [← h]
      exact List.take_append_drop _ _
    rw [eq] at step
    exact step
  · exact .refl _

theorem copy_sound {a ρ} (h : Covers a ρ) (d s : Path) :
    Covers (copy a d s) (ρ ∘ redirect d s) := by
  constructor
  · intro p q eq
    exact .trans (redirect_reachable a d s p)
      (.trans (lift_reach (fun _ _ step => Or.inl step) (h.1 _ _ eq))
        (.symm (redirect_reachable a d s q)))
  · intro p q same
    exact h.2 _ _ same

def merge (a b : Evidence) : Evidence :=
  ⟨fun p q => a.links p q ∨ b.links p q, fun p => common (a.witness p) (b.witness p)⟩

-- Includes the exit captured at a throw, even if normal continuation
-- subsequently overwrites that reference.
theorem merge_sound {a b ρ} (h : Covers a ρ ∨ Covers b ρ) : Covers (merge a b) ρ := by
  constructor
  · intro p q eq
    rcases h with l | r
    · exact lift_reach (fun _ _ step => Or.inl step) (l.1 p q eq)
    · exact lift_reach (fun _ _ step => Or.inr step) (r.1 p q eq)
  · intro p q same
    have both := common_sound (a.witness p) (b.witness p) (a.witness q) (b.witness q) same
    rcases h with l | r
    · exact l.2 p q both.1
    · exact r.2 p q both.2

-- A selected control-flow path records its reference copies. Ordinary
-- leaf writes do not change the path-to-location map. A throwing call
-- selects the prefix up to the throw; its suffix never executes.
abbrev Script := List (Path × Path)

def run (ρ : Locations) : Script → Locations
  | [] => ρ
  | (d, s) :: rest => run (ρ ∘ redirect d s) rest

def analyze (a : Evidence) : Script → Evidence
  | [] => a
  | (d, s) :: rest => analyze (copy a d s) rest

theorem run_sound {a ρ} (h : Covers a ρ) (code : Script) :
    Covers (analyze a code) (run ρ code) := by
  induction code generalizing a ρ with
  | nil => exact h
  | cons pair _ ih => exact ih (copy_sound h pair.1 pair.2)

def exits (a : Evidence) : Script → Evidence
  | [] => a
  | (d, s) :: rest => merge a (exits (copy a d s) rest)

theorem caught_prefix_sound {a ρ} (h : Covers a ρ) (done pending : Script) :
    Covers (exits a (done ++ pending)) (run ρ done) := by
  induction done generalizing a ρ with
  | nil =>
    cases pending with
    | nil => exact h
    | cons pair rest => exact merge_sound (.inl h)
  | cons pair rest ih => exact merge_sound (.inr (ih (copy_sound h pair.1 pair.2)))

-- The head test compares evidence only, without consulting concrete
-- locations. It admits any set of back edges (including next).
def Includes (head back : Evidence) :=
  (∀ p q, back.links p q → head.links p q) ∧
  (∀ p q, Same (head.witness p) (head.witness q) → Same (back.witness p) (back.witness q))

theorem weaken {head back ρ} (sub : Includes head back) (h : Covers back ρ) :
    Covers head ρ :=
  ⟨fun p q eq => lift_reach sub.1 (h.1 p q eq),
   fun p q same => h.2 p q (sub.2 p q same)⟩

def follows (body : Script → Prop) (a b : Locations) :=
  ∃ code, body code ∧ b = run a code

inductive Trips (step : Locations → Locations → Prop) (start : Locations) : Locations → Prop where
  | zero : Trips step start start
  | more {a b} : Trips step start a → step a b → Trips step start b

theorem loop_sound {body start finish} {head : Evidence}
    (entry : Covers head start)
    (stable : ∀ code, body code → Includes head (analyze head code))
    (trips : Trips (follows body) start finish) : Covers head finish := by
  induction trips with
  | zero => exact entry
  | more _ edge ih =>
    obtain ⟨code, allowed, rfl⟩ := edge
    exact weaken (stable code allowed) (run_sound ih code)

-- Discharge both alias premises of write_sound, using the relations above.
theorem path_write_sound {a ρ} (h : Covers a ρ) (p q : Path)
    [Decidable (Reach a.links p q)] [Decidable (Same (a.witness p) (a.witness q))]
    (old written : Field α) (before after : Option α)
    (h₁ : Admits old before) (h₂ : Admits written after) :
    Admits (transfer (decide (Reach a.links p q)) (decide (Same (a.witness p) (a.witness q)))
      old written) (if ρ p = ρ q then after else before) := by
  exact write_sound (ρ p) (ρ q) _ _ (fun eq => decide_eq_true (h.1 p q eq))
    (fun same => h.2 p q (of_decide_eq_true same)) old written before after h₁ h₂

-- A single theorem connects the initial allocation discipline, stabilized
-- loop head and the caught state at any prefix after the loop.
theorem loop_then_catch {start finish label : Locations} {head : Evidence} {body : Script → Prop}
    (fresh : ∀ p q, start p = start q → p = q)
    (unique : ∀ p q, label p = label q → p = q)
    (entry : Includes head (initial label))
    (stable : ∀ code, body code → Includes head (analyze head code))
    (trips : Trips (follows body) start finish) (done pending : Script) :
    Covers (exits head (done ++ pending)) (run finish done) := by
  have first := weaken entry (initial_sound start label fresh unique)
  exact caught_prefix_sound (loop_sound first stable trips) done pending

end RecordWrite
