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

end RecordWrite
