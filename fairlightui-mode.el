;;; fairlightui-mode.el --- Major mode for fairlightui .fui documents -*- lexical-binding: t; -*-

;; Author: synth4
;; Keywords: languages
;; Package-Requires: ((emacs "26.1"))

;;; Commentary:

;; A major mode for `.fui', the declarative UI language described in
;; botdocs/fairlightui-language.md and implemented in crates/fairlightui-lang.
;;
;; The vocabulary here is taken from the interpreter rather than from the
;; document, so the two agree on the closed lists that matter: the flags a
;; bare name may be (`parse.rs' FLAGS), the top-level blocks, the widget
;; registry (`build.rs'), the enumerated property settings (`props.rs') and
;; the standard material table (`fairlightui-widgets/src/theme.rs').
;;
;; A `#rrggbb' literal is drawn in its own colour, which is what a palette
;; sheet is for.  Set `fairlightui-colorize-hex' to nil for a plain face.
;;
;; Install:
;;
;;   (add-to-list 'load-path "/path/to/synth4")
;;   (require 'fairlightui-mode)
;;
;; `.fui' files then open in this mode.

;;; Code:

(defgroup fairlightui nil
  "Editing fairlightui documents."
  :group 'languages
  :prefix "fairlightui-")

(defcustom fairlightui-indent-offset 4
  "Number of columns one nesting level indents by."
  :type 'integer
  :group 'fairlightui)

(defcustom fairlightui-colorize-hex t
  "Whether to draw a `#rrggbb' literal in the colour it names."
  :type 'boolean
  :group 'fairlightui)


;;; Vocabulary

(defconst fairlightui-block-keywords
  '("lighting" "materials" "palette" "model")
  "Top-level blocks that are a name followed by a brace.")

(defconst fairlightui-elements
  '("row" "column" "stack" "scene" "text" "path" "columns"
    "panel" "knob" "slider" "response_slider" "meter" "stereo_meter"
    "button" "heading")
  "Structural elements, drawing leaves and the widget registry.")

(defconst fairlightui-flags
  '("clip" "square" "wrap" "top_down" "normalize" "inset")
  "Properties that may be written bare, meaning `: true'.

A closed list in the parser, and it has to be one: inside a property run a
bare name is otherwise ambiguous with the start of a sibling element.")

(defconst fairlightui-functions
  '("lerp" "clamp" "min" "max" "abs" "floor" "round" "sin" "cos" "sqrt"
    "format")
  "The closed list of functions an expression may call.")

(defconst fairlightui-value-names
  '(;; profile
    "flat" "dome" "bevel" "groove"
    ;; travel, and the extent that only layout knows
    "vertical" "horizontal" "own"
    ;; grain
    "radial" "linear"
    ;; role
    "none" "group" "label" "button" "knob" "slider" "meter" "checkbox"
    "text_field" "scroll_area" "list" "list_item"
    ;; align, justify, text align and valign
    "stretch" "start" "center" "end" "space_between"
    "left" "right" "top" "bottom"
    ;; line cap
    "butt" "round" "square"
    ;; the standard material table
    "default" "rubber" "matte-plastic" "satin-paint" "anodised-aluminium"
    "lens" "gloss-lacquer" "glass" "cast-metal" "bare-aluminium"
    "polished-metal" "brushed-metal" "turned-metal")
  "Enumerated settings, recognised only in a value position.")

(defconst fairlightui--ident "[A-Za-z_][A-Za-z0-9_-]*"
  "An identifier.  A hyphen joins one, so `matte-plastic' is a name.")

(defconst fairlightui--element-regexp
  (regexp-opt fairlightui-elements 'symbols))


;;; Font lock

(defun fairlightui--hex-face (text)
  "Face for the colour literal TEXT."
  (if (not fairlightui-colorize-hex)
      'font-lock-constant-face
    (let* ((n (string-to-number (substring text 1) 16))
           (r (ash n -16))
           (g (logand (ash n -8) 255))
           (b (logand n 255))
           ;; Rec. 709 luma, only to pick a legible foreground.
           (luma (/ (+ (* 0.2126 r) (* 0.7152 g) (* 0.0722 b)) 255.0)))
      (list :background text :foreground (if (> luma 0.5) "black" "white")))))

(defun fairlightui--match-element (limit)
  "Search to LIMIT for an element name in item-head position.

An element begins a line or follows a brace.  A name followed by a colon is
a property or a record field instead, which is what tells `text:' in a table
apart from a `text' leaf."
  (let (found)
    (while (and (not found)
                (re-search-forward fairlightui--element-regexp limit t))
      (let ((beg (match-beginning 1))
            (end (match-end 1))
            (data (match-data)))
        ;; `syntax-ppss' moves point and may clobber the match, so nothing
        ;; below runs outside a `save-excursion'.
        (setq found
              (and (not (eq (char-after end) ?:))
                   (save-excursion
                     (let ((state (syntax-ppss beg)))
                       (not (or (nth 3 state) (nth 4 state)))))
                   (save-excursion
                     (goto-char beg)
                     (skip-chars-backward " \t")
                     (or (bolp) (memq (char-before) '(?{ ?}))))))
        (set-match-data data)
        (goto-char end)))
    found))

(defun fairlightui--match-interpolation (limit)
  "Search to LIMIT for a `{expr}' hole inside a string literal."
  (let (found)
    (while (and (not found)
                (re-search-forward "{[^{}\"\n]*}" limit t))
      (let ((end (match-end 0))
            (data (match-data)))
        (setq found (save-excursion (nth 3 (syntax-ppss (match-beginning 0)))))
        (set-match-data data)
        (goto-char end)))
    found))

(defconst fairlightui-font-lock-keywords
  `(("#[0-9a-fA-F]\\{6\\}"
     0 (fairlightui--hex-face (match-string-no-properties 0)) t)

    (fairlightui--match-interpolation 0 font-lock-variable-name-face prepend)

    ;; `lighting {', and the three other blocks that own a brace.
    (,(concat (regexp-opt fairlightui-block-keywords 'symbols) "[ \t\n]*{")
     1 font-lock-keyword-face)

    ;; `scene 840 x 340', where the `x' is a separator rather than a name.
    ("^[ \t]*\\(scene\\)\\_>[^{\n]*?[ \t]\\(x\\)[ \t]"
     (1 font-lock-keyword-face) (2 font-lock-keyword-face))

    (,(concat "\\_<\\(let\\)\\_>[ \t]+\\(" fairlightui--ident "\\)")
     (1 font-lock-keyword-face) (2 font-lock-variable-name-face))

    ;; `for x in xs' and `for (i, x) in xs'.
    (,(concat "\\_<\\(for\\)\\_>[ \t]*(?[ \t]*\\(" fairlightui--ident
              "\\)\\(?:[ \t]*,[ \t]*\\(" fairlightui--ident "\\)\\)?")
     (1 font-lock-keyword-face)
     (2 font-lock-variable-name-face)
     (3 font-lock-variable-name-face nil t))

    (,(regexp-opt '("if" "else" "for" "in" "not" "let") 'symbols)
     1 font-lock-keyword-face)

    (fairlightui--match-element 1 font-lock-function-name-face)

    ;; A property, and a record field, which look the same on purpose.
    (,(concat "\\_<\\(" fairlightui--ident "\\)\\_>:")
     1 font-lock-variable-name-face)

    (,(regexp-opt fairlightui-flags 'symbols) 1 font-lock-variable-name-face)

    ;; The two roots a path may start from.  `model[p.slot]' is one too.
    ("\\_<\\(theme\\|model\\)\\_>[.[]" 1 font-lock-builtin-face)

    ;; `t', the time in seconds, is in scope everywhere.
    ("\\_<t\\_>" 0 font-lock-builtin-face)

    (,(concat (regexp-opt fairlightui-functions 'symbols) "[ \t]*(")
     1 font-lock-function-name-face)

    (,(concat "[:,([][ \t]*" (regexp-opt fairlightui-value-names t) "\\_>")
     1 font-lock-constant-face)

    (,(regexp-opt '("true" "false") 'symbols) 1 font-lock-constant-face)

    ;; A number, and its unit if it has one.  A bare number in a length
    ;; position is logical pixels.
    ("\\_<[0-9]+\\(?:\\.[0-9]+\\)?\\(px\\|db\\|deg\\|%\\)?"
     (0 font-lock-constant-face)
     (1 font-lock-type-face nil t)))
  "Font lock rules for `fairlightui-mode'.")


;;; Indentation

(defun fairlightui--previous-code-line-end (floor)
  "Move to the end of the nearest code line above point, after FLOOR.

Returns nil at the top of the block, or when only blank and comment lines
lie between."
  (let (found)
    (while (and (not found) (zerop (forward-line -1)) (>= (point) floor))
      (end-of-line)
      (skip-chars-backward " \t")
      (let ((state (save-excursion (syntax-ppss (point)))))
        (cond
         ;; A trailing `// ...' is not the line's code; look before it.
         ((nth 4 state) (goto-char (nth 8 state))
                        (skip-chars-backward " \t")
                        (unless (bolp) (setq found t)))
         ((> (point) (line-beginning-position)) (setq found t)))))
    found))

(defun fairlightui--continuation-column (open)
  "Column a property continuation line aligns to, or nil.

A document wraps a long property run under the element's first argument,
which is what the checked-in examples do:

    knob id:input
         bind:model.input

OPEN is the innermost open brace."
  (when (and (eq (char-after open) ?{)
             (save-excursion
               (beginning-of-line)
               (looking-at (concat "[ \t]*" fairlightui--ident ":"))))
    (save-excursion
      (beginning-of-line)
      (when (fairlightui--previous-code-line-end (1+ open))
        (let ((eol (point))
              (bol (line-beginning-position)))
          ;; Only a line at this depth, ending on a value rather than on an
          ;; opener, continues into ours.
          (when (and (eq (nth 1 (save-excursion (syntax-ppss eol))) open)
                     (not (memq (char-before eol) '(?{ ?\[ ?\( ?,))))
            (goto-char bol)
            (cond
             ;; The previous line is itself a continuation, or a property in
             ;; a `model'-style block; stay in its column.
             ((looking-at (concat "[ \t]*" fairlightui--ident ":"))
              (current-indentation))
             ;; An element head: align under whatever followed its name,
             ;; which is the first argument when there is one and the first
             ;; property otherwise.
             ((looking-at (concat "[ \t]*\\(" fairlightui--ident
                                  "\\)[ \t]+[^ \t\n]"))
              (goto-char (match-end 1))
              (skip-chars-forward " \t")
              (current-column)))))))))

(defun fairlightui--block-indent (open)
  "Indentation for a line inside the bracket at OPEN."
  (save-excursion
    (goto-char open)
    (if (and (memq (char-after) '(?\( ?\[))
             (progn (forward-char 1)
                    (skip-chars-forward " \t")
                    (not (eolp))))
        ;; Something follows the opener on its line, so align under it.
        (current-column)
      (goto-char open)
      (+ (current-indentation) fairlightui-indent-offset))))

(defun fairlightui-calculate-indent ()
  "Indentation for the current line, or nil to leave it alone."
  (save-excursion
    (beginning-of-line)
    (let* ((state (save-excursion (syntax-ppss (point))))
           (open (nth 1 state)))
      (cond
       ;; Inside a string or a block comment that began above: not ours.
       ((or (nth 3 state) (nth 4 state)) nil)
       ((null open) 0)
       ((looking-at "[ \t]*[]})]")
        (save-excursion (goto-char open) (current-indentation)))
       (t (or (fairlightui--continuation-column open)
              (fairlightui--block-indent open)))))))

(defun fairlightui-indent-line ()
  "Indent the current line as fairlightui source."
  (interactive)
  (let ((indent (fairlightui-calculate-indent)))
    (when indent
      (if (<= (current-column) (current-indentation))
          (indent-line-to indent)
        (save-excursion (indent-line-to indent))))))


;;; The mode

(defvar fairlightui-mode-syntax-table
  (let ((table (make-syntax-table)))
    (modify-syntax-entry ?_ "_" table)
    ;; `//' to end of line, and `/* */'.
    (modify-syntax-entry ?/ ". 124" table)
    (modify-syntax-entry ?* ". 23b" table)
    (modify-syntax-entry ?\n ">" table)
    (modify-syntax-entry ?\" "\"" table)
    (modify-syntax-entry ?\\ "\\" table)
    ;; A hyphen joins a name but still subtracts, so it is punctuation and
    ;; the names that contain one are spelled out in the keywords.
    (dolist (c '(?- ?+ ?. ?: ?, ?= ?< ?> ?& ?| ?# ?% ?!))
      (modify-syntax-entry c "." table))
    (modify-syntax-entry ?\( "()" table)
    (modify-syntax-entry ?\) ")(" table)
    (modify-syntax-entry ?\[ "(]" table)
    (modify-syntax-entry ?\] ")[" table)
    (modify-syntax-entry ?{ "(}" table)
    (modify-syntax-entry ?} "){" table)
    table)
  "Syntax table for `fairlightui-mode'.")

(defvar fairlightui-imenu-generic-expression
  `(("Bindings" ,(concat "^let[ \t]+\\(" fairlightui--ident "\\)") 1)
    ("Blocks" "^\\(lighting\\|materials\\|palette\\|model\\|scene\\)\\_>" 1)
    ("Controls" ,(concat "\\_<id:[ \t]*\\(" fairlightui--ident "\\)") 1))
  "Imenu rules for `fairlightui-mode'.")

;;;###autoload
(define-derived-mode fairlightui-mode prog-mode "FairlightUI"
  "Major mode for editing fairlightui `.fui' documents."
  :syntax-table fairlightui-mode-syntax-table
  (setq-local font-lock-defaults '(fairlightui-font-lock-keywords))
  (setq-local comment-start "// ")
  (setq-local comment-end "")
  (setq-local comment-start-skip "\\(//+\\|/\\*+\\)[ \t]*")
  (setq-local indent-line-function #'fairlightui-indent-line)
  ;; A continuation line aligns on a column, which a tab cannot promise.
  (setq-local indent-tabs-mode nil)
  (setq-local electric-indent-chars
              (append "{}[]()" electric-indent-chars))
  (setq-local imenu-generic-expression fairlightui-imenu-generic-expression)
  (setq-local parse-sexp-ignore-comments t))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.fui\\'" . fairlightui-mode))

(provide 'fairlightui-mode)

;;; fairlightui-mode.el ends here
