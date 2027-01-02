/-!
  # FerroUI.Printing: images that are written once

  The model of `image_object` in `pdf/mod.rs` and of `Resources::image` in `xps/mod.rs`. An image is
  known by its key, which is its size and a hash of its pixels.
-/

namespace FerroLean.Src.FerroUIPrinting.WrittenImages

variable {Key : Type} [DecidableEq Key]

/-- The keys after an image is asked for, and its index among them. -/
def image (keys : List Key) (key : Key) : List Key × Nat :=
  if key ∈ keys then (keys, keys.idxOf key) else (keys ++ [key], keys.length)

/-- `pdf/mod.rs`: the index is that of the image that was asked for, whichever pages were before. -/
theorem printing_image_index_has_the_image (keys : List Key) (key : Key) :
    (image keys key).1[(image keys key).2]? = some key := by
  by_cases h : key ∈ keys
  · have h_lt : keys.idxOf key < keys.length := List.idxOf_lt_length_of_mem h
    simp [image, h, List.getElem?_eq_getElem h_lt, List.getElem_idxOf h_lt]
  · simp [image, h]

/-- `xps/mod.rs`: no image is written twice, and the ones that are written keep their index. -/
theorem printing_images_are_written_once (keys : List Key) (key : Key) (h : keys.Nodup) :
    (image keys key).1.Nodup ∧ ∀ index < keys.length, (image keys key).1[index]? = keys[index]? := by
  by_cases h_in : key ∈ keys
  · simp [image, h_in, h]
  · refine ⟨?_, fun index h_index => ?_⟩
    · simp only [image, h_in, ↓reduceIte, List.nodup_append, true_and, h]
      refine ⟨by simp, ?_⟩
      intro a h_a b h_b
      rw [List.mem_singleton] at h_b
      subst h_b
      exact fun h_same => h_in (h_same ▸ h_a)
    · simp [image, h_in, List.getElem?_append_left h_index]

end FerroLean.Src.FerroUIPrinting.WrittenImages
