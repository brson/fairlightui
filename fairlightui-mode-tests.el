;;; fairlightui-mode-tests.el --- Tests for fairlightui-mode -*- lexical-binding: t; -*-

;;; Commentary:

;; Run from the repository root: `just test-mode', or
;;
;;   emacs -Q --batch -l fairlightui-mode-tests.el
;;
;; The strongest check here is the indentation one, which reindents every
;; document in the tree and requires the result to be the file it started
;; from.  The documents are the only formatting authority there is.

;;; Code:

(eval-and-compile
  (add-to-list 'load-path
               (file-name-directory
                (or load-file-name
                    (bound-and-true-p byte-compile-current-file)
                    buffer-file-name
                    default-directory))))
(require 'fairlightui-mode)
(require 'ert)
(require 'imenu)

(defun fui--faces (src)
  "Alist of (TEXT . FACE) for every fontified run in SRC."
  (with-temp-buffer
    (insert src)
    (fairlightui-mode)
    (font-lock-ensure)
    (let (out (pos (point-min)))
      (while (< pos (point-max))
        (let* ((next (next-single-property-change pos 'face nil (point-max)))
               (face (get-text-property pos 'face)))
          (when face
            (push (cons (buffer-substring-no-properties pos next) face) out))
          (setq pos next)))
      (nreverse out))))

(defun fui--face-of (src text)
  (cdr (assoc text (fui--faces src))))

(ert-deftest fui-element-vs-property ()
  ;; `text' against a brace is an element; `content' against an `=' is a
  ;; property; neither can be mistaken for the other any more.
  (let ((src "scene {\n    size = (10px, 10px)\n    text { content = \"hi\" }\n}\n"))
    (should (eq (fui--face-of src "text") 'font-lock-function-name-face))
    (should (eq (fui--face-of src "content") 'font-lock-variable-name-face))
    (should (eq (fui--face-of src "scene") 'font-lock-keyword-face))))

(ert-deftest fui-a-record-field-named-for-an-element-is-a-field ()
  ;; `text = "0"' inside a marks table is a field, not a `text' leaf.
  (let ((src "let marks = [{ text = \"0\", at = 0.25 }]\n"))
    (should (eq (fui--face-of src "text") 'font-lock-variable-name-face))))

(ert-deftest fui-flags-need-no-list ()
  (dolist (name '("clip" "normalize" "inset" "some_flag_invented_today"))
    (let ((src (format "stack {\n    %s\n    gap = 4px\n}\n" name)))
      (should (eq (fui--face-of src name) 'font-lock-variable-name-face))))
  ;; Separated by `;' rather than by a newline, which is the same member.
  (let ((src "panel { inset; grow = 1 }\n"))
    (should (eq (fui--face-of src "inset") 'font-lock-variable-name-face)))
  ;; A name alone in a list is a value, not a flag.
  (let ((src "let ms = [\n    matte_plastic\n    satin_paint\n]\n"))
    (should-not (eq (fui--face-of src "matte_plastic")
                    'font-lock-variable-name-face))))

(ert-deftest fui-units-are-typed ()
  (let ((src "stack { w = 200px; h = 50pct; gain = -36db }\n"))
    (should (eq (fui--face-of src "px") 'font-lock-type-face))
    (should (eq (fui--face-of src "pct") 'font-lock-type-face))
    (should (eq (fui--face-of src "db") 'font-lock-type-face)))
  (let ((src "lighting { key_azimuth = -25deg; phase = 90deg }\n"))
    (should (eq (fui--face-of src "deg") 'font-lock-type-face)))
  (let ((src "text { size = 7sp }\n"))
    (should (eq (fui--face-of src "sp") 'font-lock-type-face)))
  (let ((src "stack { transition = spring(150ms) }\n"))
    (should (eq (fui--face-of src "ms") 'font-lock-type-face))))

(ert-deftest fui-word-operators-are-keywords ()
  (let ((src "let on = model.a and model.b or not model.c\n"))
    (dolist (w '("and" "or" "not"))
      (should (eq (fui--face-of src w) 'font-lock-keyword-face)))))

(ert-deftest fui-a-for-key-is-a-keyword-and-a-field-named-key-is-not ()
  (should (eq (fui--face-of "for row in model.rows key row.id {\n" "key")
              'font-lock-keyword-face))
  (should-not (eq (fui--face-of "let r = { key = 1 }\n" "key")
                  'font-lock-keyword-face)))

(ert-deftest fui-snake-case-materials-are-constants ()
  (let ((src "stack { finish = { material = anodised_aluminium } }\n"))
    (should (eq (fui--face-of src "anodised_aluminium") 'font-lock-constant-face))))

(defun fui--reindent (src)
  (with-temp-buffer
    (insert src)
    (fairlightui-mode)
    (indent-region (point-min) (point-max))
    (buffer-string)))

(ert-deftest fui-indents-the-checked-in-documents-as-written ()
  ;; The strongest check available: every document in the tree is already
  ;; formatted the way its author wants, so reindenting must be a no-op.
  (dolist (path '("crates/fairlightui-lang/examples/swatches.fui"
                  "crates/fairlightui-lang/examples/compressor.fui"
                  "crates/fairlightui-view/examples/showcase/showcase.fui"
                  "crates/fairlightui-lang/examples/tiles.fui"
                  "crates/fairlightui-view/examples/nonogram/nonogram.fui"
                  "crates/fairlightui-view/examples/nonogram/setting.fui"
                  "crates/fairlightui-view/examples/nonogram/choice.fui"
                  "crates/fairlightui-view/examples/nonogram/clue.fui"
                  "crates/fairlightui-view/examples/nonogram/board.fui"
                  "crates/fairlightui-view/examples/mixer/mixer.fui"
                  "crates/fairlightui-view/examples/typography/typography.fui"
                  "crates/fairlightui-view/examples/glyphs/glyphs.fui"
                  "crates/fairlightui-view/examples/glyphs/glyph.fui"
                  "crates/fairlightui-view/examples/finish/finish.fui"
                  "uilib/button.fui"
                  "uilib/switch.fui"
                  "uilib/cell.fui"
                  "uilib/bar.fui"
                  "uilib/slider.fui"
                  "uilib/response_slider.fui"
                  "uilib/knob.fui"
                  "uilib/meter.fui"
                  "uilib/stereo_meter.fui"
                  "uilib/panel.fui"
                  "uilib/heading.fui"
                  "uilib/prelude.fui"
                  "uilib/stacked_slider.fui"
                  "crates/fairlightui-inspector/src/inspector.fui"))
    (let* ((src (with-temp-buffer (insert-file-contents path) (buffer-string)))
           (out (fui--reindent src)))
      (unless (equal src out)
        ;; Report the first line that moved rather than the whole file.
        (let ((a (split-string src "\n")) (b (split-string out "\n")) (n 1))
          (while (and a b (equal (car a) (car b)))
            (setq a (cdr a) b (cdr b) n (1+ n)))
          (ert-fail (format "%s:%d\n  want %S\n  got  %S" path n (car a) (car b))))))))

(ert-deftest fui-a-use-names-an-element ()
  (let ((src "use \"button.fui\" as lib_button\nprops { label = \"OK\" }\nscene { size = (1px, 1px); column { children } }\n"))
    (should (eq (fui--face-of src "use") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "as") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "lib_button") 'font-lock-function-name-face))
    (should (eq (fui--face-of src "props") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "children") 'font-lock-keyword-face))))

(ert-deftest fui-a-library-use-names-an-element ()
  (let ((src "use uilib/button as lib_button\nscene { size = (1px, 1px) }\n"))
    (should (eq (fui--face-of src "use") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "as") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "lib_button") 'font-lock-function-name-face))))

(ert-deftest fui-a-slot-is-marked-in-or-out ()
  (let ((src "model {\n  in fresh = 0\n  out solved = false\n}\n"))
    (should (eq (fui--face-of src "in") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "out") 'font-lock-keyword-face))
    (should (eq (fui--face-of src "fresh") 'font-lock-variable-name-face))))

(ert-deftest fui-a-declaration-names-a-property-and-a-type ()
  ;; The name is the property and what follows its colon is a type, whose
  ;; last word is not taken for a property by the `=' after it.
  (let ((src "props {\n  align: start | center = center\n  in n: int = 2\n}\n"))
    (should (eq (fui--face-of src "align") 'font-lock-variable-name-face))
    (should (eq (fui--face-of src "start | center") 'font-lock-type-face))
    (should (eq (fui--face-of src "n") 'font-lock-variable-name-face))
    (should (eq (fui--face-of src "int") 'font-lock-type-face))
    (should (eq (fui--face-of src "in") 'font-lock-keyword-face))))

(ert-deftest fui-a-theme-block-is-a-block ()
  (let ((src "theme {\n  bg_inset = { albedo = #303a48, material = matte_plastic }\n}\n"))
    (should (eq (fui--face-of src "theme") 'font-lock-keyword-face))))

(ert-deftest fui-pressed-and-hovered-are-builtins ()
  (let ((src "stack { id = hit; elevation = if pressed { -0.5px } else { 1px } }\n"))
    (should (eq (fui--face-of src "pressed") 'font-lock-builtin-face))))

(ert-deftest fui-text-scale-is-a-builtin ()
  (let ((src "let label_size = 7px * text_scale\n"))
    (should (eq (fui--face-of src "text_scale") 'font-lock-builtin-face))))

(ert-deftest fui-imenu-finds-controls-and-bindings ()
  (with-temp-buffer
    (insert-file-contents "crates/fairlightui-lang/examples/compressor.fui")
    (fairlightui-mode)
    (let* ((index (funcall imenu-create-index-function))
           (controls (mapcar #'car (cdr (assoc "Controls" index))))
           (bindings (mapcar #'car (cdr (assoc "Bindings" index))))
           (blocks (mapcar #'car (cdr (assoc "Blocks" index)))))
      (should (member "input" controls))
      (should (member "resp" controls))
      (should (member "params" bindings))
      (should (member "scene" blocks))
      (should (member "lighting" blocks)))))

(provide 'fairlightui-mode-tests)

;;; fairlightui-mode-tests.el ends here
