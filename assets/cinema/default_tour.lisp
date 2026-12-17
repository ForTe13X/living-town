;; SURVIVAL-LAB v50 — Default Sandboxed Lisp Cinema Director Preset
;; Compatible with `lisp_film.rs` (`SExpr`, 16-op blocklist, max depth <= 24, zero-frame-drift 600f @ 24fps).
;; Coordinate system: Right-handed, Y-up, Cooke Speed Panchro 35mm full-frame optics.

(deffilm survival_lab_default_tour "Survival Lab Default Tour — 25.0s Living-World 35mm Showcase (600 Frames @ 24fps)")

(defrender
  (fps 24)
  (total-frames 600)
  (physics-hz 240)
  (sky-zenith 0.18 0.27 0.42)
  (sky-horizon 0.78 0.72 0.64)
  (cloud-break-dir 0.58 0.46 -0.67)
  (exposure -0.05))

;; (shot id name start_frame end_frame lens0_mm lens1_mm roll_deg
;;       cam0_x cam0_y cam0_z  cam1_x cam1_y cam1_z
;;       look0_x look0_y look0_z  look1_x look1_y look1_z
;;       fog0 fog1 aperture)
(defshots
  (shot 1 "Boulevard Cobbles"     0  96  32.0  35.0  0.0  -11.40  1.55   8.60   -6.20  1.68   6.80    0.80  2.20  -0.50    0.60  2.15  -0.60   0.14 0.12 0.014)
  (shot 2 "Cafe Terrace Pullback" 96 204  50.0  58.0  0.0   -4.20  1.52   4.40   -1.80  1.46   3.60    0.90  1.15  -1.40    1.10  1.20  -1.80   0.10 0.10 0.018)
  (shot 3 "Konbini Threshold"    204 294  40.0  45.0  0.0   -0.35  1.65   2.95    1.10  1.62   0.40    1.55  1.55  -3.60    1.85  1.45  -4.80   0.08 0.09 0.016)
  (shot 4 "Civic Plaza Crowd"    294 396  28.0  32.0  0.0    4.80  2.35   7.60    8.40  3.10   9.20   -1.80  1.80  -0.80    0.20  1.95  -2.20   0.12 0.14 0.010)
  (shot 5 "Alpine Switchback"    396 492  65.0  72.0  0.0   -5.80  3.10   6.20   -2.40  4.20   4.80    1.80  4.40  -6.20    2.20  5.10  -7.20   0.18 0.15 0.012)
  (shot 6 "Haussmann Crane"      492 600  35.0  28.0  0.0   -9.60  4.40  11.40  -14.20  8.60  16.80    2.20  4.20  -0.80    0.80  3.60  -2.40   0.12 0.16 0.008))
