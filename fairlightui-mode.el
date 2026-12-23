;;; fairlightui-mode.el --- Major mode for fairlightui .fui documents -*- lexical-binding: t; -*-

;; Author: synth4
;; Keywords: languages
;; Package-Requires: ((emacs "26.1"))

;;; Commentary:

;; A major mode for `.fui', the declarative UI language described in
;; botdocs/fairlightui-language.md and implemented in crates/fairlightui-lang.
;;
;; The vocabulary here is taken from the interpreter rather than from the
;; document, so the two agree on the closed lists that matter: the top-level
;; blocks, the widget registry (`build.rs' ELEMENTS), the functions (`env.rs'
;; FUNCTIONS), the enumerated property settings (`props.rs') and the standard
;; material table (`fairlightui-widgets/src/theme.rs').
;;
;; A member starts with a name and what follows it says which kind it is:
;; `name = value' is a property, as is the name in `name: type = value', `name { ... }' is an element, and a name on
;; its own is a flag.  That is a lexical distinction, so this mode makes it the
;; same way the parser does rather than guessing.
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

(defcustom fairlightui-indent-offset 2
  "Number of columns one nesting level indents by."
  :type 'integer
  :group 'fairlightui)

(defcustom fairlightui-colorize-hex t
  "Whether to draw a `#rrggbb' literal in the colour it names."
  :type 'boolean
  :group 'fairlightui)


;;; Vocabulary

(defconst fairlightui-block-keywords
  '("lighting" "materials" "palette" "theme" "model" "props" "events" "scene")
  "Top-level blocks, each a name followed by a brace.")

(defconst fairlightui-elements
  '("row" "column" "stack" "text" "path" "columns" "icon")
  "Structural elements and drawing leaves.

`build.rs' ELEMENTS, in the same order.  `scene' is a block rather than an
element, so it is in `fairlightui-block-keywords'.")

(defconst fairlightui-functions
  '("lerp" "clamp" "min" "max" "abs" "floor" "round" "sin" "cos" "sqrt"
    "fill" "fixed" "signed" "oklch" "linear_rgb" "mix" "lighten" "darken"
    "saturate" "desaturate" "metal")
  "The closed list of functions an expression may call.")

(defconst fairlightui-units
  '("px" "pct" "db" "deg" "ms" "sp")
  "The suffixes a number may carry.

A number in a position that has a unit writes it, and one in a position that
has none must not, so a suffix is worth seeing.")

(defconst fairlightui-value-names
  '(;; profile
    "flat" "dome" "bevel" "groove" "cylinder" "edge"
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
    ;; the prelude's material table
    "default" "matte_plastic" "anodised_aluminium" "lens")
  "Enumerated settings, recognised only in a value position.")

(defconst fairlightui--ident "[A-Za-z_][A-Za-z0-9_]*"
  "An identifier.

No hyphens: a `-' subtracts, which is why `matte_plastic' is one word.")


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

(defun fairlightui--match-flag (limit)
  "Search to LIMIT for a flag: a name that is a whole member on its own.

There is no list of these.  A bare name is `= true' wherever a member may
go, so what identifies one is its position -- a separator on each side, and
a brace rather than a bracket around it, since a name alone in a list is a
value."
  (let (found)
    (while (and (not found)
                (re-search-forward
                 (concat "\\(?:^\\|[{;,]\\)[ \t]*\\(" fairlightui--ident
                         "\\)[ \t]*\\(?:[;,}]\\|$\\)")
                 limit t))
      (let ((beg (match-beginning 1))
            (end (match-end 1))
            (data (match-data)))
        ;; `syntax-ppss' moves point and may clobber the match, so nothing
        ;; below runs outside a `save-excursion'.
        (setq found
              (save-excursion
                (let* ((state (syntax-ppss beg))
                       (open (nth 1 state)))
                  (and (not (or (nth 3 state) (nth 4 state)))
                       open
                       (eq (char-after open) ?{)))))
        (set-match-data data)
        ;; Resume at the name's end rather than the match's, so the trailing
        ;; separator is still there to be the next member's leading one.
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

    ;; `lighting {', and the five other blocks that own a brace.
    (,(concat (regexp-opt fairlightui-block-keywords 'symbols) "[ \t\n]*{")
     1 font-lock-keyword-face)

    (,(concat "\\_<\\(let\\)\\_>[ \t]+\\(" fairlightui--ident "\\)")
     (1 font-lock-keyword-face) (2 font-lock-variable-name-face))

    ;; `use uilib/button as lib_button' or `use "button.fui" as lib_button',
    ;; whose alias is an element.
    (,(concat "^\\(use\\)\\_>[ \t]+\\(?:\"[^\"\n]*\"\\|"
              fairlightui--ident "\\(?:/" fairlightui--ident "\\)+\\)"
              "[ \t]+\\(as\\)\\_>[ \t]+\\("
              fairlightui--ident "\\)")
     (1 font-lock-keyword-face)
     (2 font-lock-keyword-face)
     (3 font-lock-function-name-face))

    ;; Where a component puts its caller's body.
    ("\\_<children\\_>" 0 font-lock-keyword-face)

    ;; `in fresh: int = 0' and `out solved: bool = false', a model slot's
    ;; direction.
    (,(concat "^[ \t]*\\(in\\|out\\)[ \t]+" fairlightui--ident "[ \t]*[=:]")
     1 font-lock-keyword-face)

    ;; `for x in xs' and `for (i, x) in xs'.
    (,(concat "\\_<\\(for\\)\\_>[ \t]*(?[ \t]*\\(" fairlightui--ident
              "\\)\\(?:[ \t]*,[ \t]*\\(" fairlightui--ident "\\)\\)?")
     (1 font-lock-keyword-face)
     (2 font-lock-variable-name-face)
     (3 font-lock-variable-name-face nil t))

    ;; `for row in rows key row.id'.  Only after a `for', since `key' is an
    ;; ordinary name everywhere else.
    ("\\_<for\\_>[^{\n]*\\_<\\(key\\)\\_>" 1 font-lock-keyword-face)

    (,(regexp-opt '("if" "else" "for" "in" "and" "or" "not" "let") 'symbols)
     1 font-lock-keyword-face)

    ;; `stack {'.  An element is a name against a brace, and a property is a
    ;; name against an `=', so nothing has to guess which a `text' is.
    (,(concat (regexp-opt fairlightui-elements 'symbols) "[ \t\n]*{")
     1 font-lock-function-name-face)

    ;; A declaration's type, `int' in `tab: int = 0', before the property
    ;; rule can take its last word for a property.
    (,(concat "\\_<" fairlightui--ident "\\_>[ \t]*:[ \t]*\\([^=\n]*[^= \t\n]\\)[ \t]*=[^=]")
     1 font-lock-type-face)

    ;; A property, and a record field, which look the same on purpose; and
    ;; the name a declaration types.
    (,(concat "\\_<\\(" fairlightui--ident "\\)\\_>[ \t]*\\(?:=[^=]\\|:\\)")
     1 font-lock-variable-name-face)

    (fairlightui--match-flag 1 font-lock-variable-name-face)

    ;; The two roots a path may start from.  `model[p.slot]' is one too.
    ("\\_<\\(theme\\|model\\)\\_>[.[]" 1 font-lock-builtin-face)

    ;; `t', the time in seconds, `window', the viewport, and `text_scale',
    ;; how much larger the reader wants text, are in scope everywhere, and
    ;; `pressed' and `hovered' are about the control around them.
    ("\\_<\\(t\\|window\\|text_scale\\|pressed\\|hovered\\)\\_>" 0 font-lock-builtin-face)

    (,(concat (regexp-opt fairlightui-functions 'symbols) "[ \t]*(")
     1 font-lock-function-name-face)

    (,(concat "[=,([][ \t]*" (regexp-opt fairlightui-value-names t) "\\_>")
     1 font-lock-constant-face)

    (,(regexp-opt '("true" "false") 'symbols) 1 font-lock-constant-face)

    ;; A number, and the unit it carries.  A position that has a unit writes
    ;; it, so the suffix is the half worth seeing.
    (,(concat "\\_<[0-9]+\\(?:\\.[0-9]+\\)?\\("
              (mapconcat #'identity fairlightui-units "\\|") "\\)?")
     (0 font-lock-constant-face)
     ;; The unit overrides, because group 0 has already painted it and a
     ;; subexpression does not repaint by default.
     (1 font-lock-type-face t t)))
  "Font lock rules for `fairlightui-mode'.")


;;; Indentation

(defun fairlightui--block-indent (open)
  "Indentation for a line inside the bracket at OPEN."
  (save-excursion
    (goto-char open)
    (if (progn (forward-char 1)
               (skip-chars-forward " \t")
               (not (eolp)))
        ;; Something follows the opener on its line, so align under it.  That
        ;; covers a property run wrapped inside an element's brace as much as
        ;; a long tuple, which is why it is not restricted to `(' and `['.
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
       (t (fairlightui--block-indent open))))))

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
    ;; `;' and `,' separate members, as a newline does, and the rest are
    ;; operators or the start of one.
    (dolist (c '(?- ?+ ?* ?. ?: ?, ?\; ?= ?< ?> ?| ?# ?!))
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
    ("Blocks" ,(concat "^" (regexp-opt fairlightui-block-keywords t) "\\_>") 1)
    ("Controls" ,(concat "\\_<id[ \t]*=[ \t]*\\(" fairlightui--ident "\\)") 1))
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
  ;; A wrapped property run aligns on a column, which a tab cannot promise.
  (setq-local indent-tabs-mode nil)
  (setq-local electric-indent-chars
              (append "{}[]()" electric-indent-chars))
  (setq-local imenu-generic-expression fairlightui-imenu-generic-expression)
  (setq-local parse-sexp-ignore-comments t))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.fui\\'" . fairlightui-mode))

(provide 'fairlightui-mode)

;;; fairlightui-mode.el ends here
