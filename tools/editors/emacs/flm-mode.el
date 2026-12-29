;;; flm-mode.el --- Major mode for FLM documents  -*- lexical-binding: t; -*-

;; Author: Philippe Faist
;; Version: 0.1.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages, tex
;; URL: https://github.com/phfaist/flm
;; SPDX-License-Identifier: MIT OR Apache-2.0

;;; Commentary:

;; A major mode for documents written in FLM, in files `*.flm'.  It highlights them, and
;; declares the language server `flm lsp' to Eglot and to lsp-mode.  To start the server
;; with each document, write in your configuration one of the following lines:
;;
;;     (add-hook 'flm-mode-hook #'eglot-ensure)
;;     (add-hook 'flm-mode-hook #'lsp-deferred)
;;
;; The highlighting describes the syntax under the default parsing settings: comments start
;; with `%%', and `$' is an ordinary character.

;;; Code:

(defgroup flm nil
  "FLM documents."
  :group 'text)

(defcustom flm-program "flm"
  "The program `flm': a name looked up in `exec-path', or an absolute path."
  :type 'string)

(defcustom flm-lsp-arguments '("lsp")
  "The arguments with which `flm-program' runs the language server.
For example, (\"lsp\" \"--network\" \"never\")."
  :type '(repeat string))

;; Both can name a program to run, so a file or a folder may not set them unasked.
(put 'flm-program 'risky-local-variable t)
(put 'flm-lsp-arguments 'risky-local-variable t)

(defface flm-heading-face '((t :inherit (bold font-lock-function-name-face)))
  "Face for the title of a heading.")

(defface flm-math-face '((t :inherit font-lock-constant-face))
  "Face for mathematics.")

(defface flm-verbatim-face '((t :inherit font-lock-string-face))
  "Face for verbatim content.")

(defvar flm-mode-syntax-table
  (let ((table (make-syntax-table text-mode-syntax-table)))
    (modify-syntax-entry ?\\ "/" table)
    (modify-syntax-entry ?% ". 12" table)
    (modify-syntax-entry ?\n ">" table)
    (modify-syntax-entry ?{ "(}" table)
    (modify-syntax-entry ?} "){" table)
    table)
  "Syntax table of `flm-mode'.")

;;; Verbatim content

(defun flm--plain-text-p (position)
  "Return whether POSITION is outside comments and verbatim content."
  (save-excursion
    (save-match-data
      (not (nth 8 (syntax-ppss position))))))

;; It is marked as a string, by its first and its last character, so that no character in it
;; has a meaning.

(defconst flm--verbatim-start
  (rx "\\" (or (seq "begin{" (group (or "verbatimtext" "verbatimcode")) "}")
               (seq (or "verbtext"
                        (seq (or "verbcode" "verba") (? "[" (* (not (any "]\n"))) "]")))
                    (* (any " \t\n"))
                    (group (not (any "a-zA-Z \t\n"))))))
  "The start of verbatim content.
Group 1 is the name of an environment, and group 2 the opening
delimiter of a command.")

(defun flm--skip-delimited (open)
  "Move after the delimiter that closes OPEN, the character before point.
Without one, move to the end of the buffer."
  (let* ((close (or (cdr (assq open '((?{ . ?}) (?\[ . ?\]) (?< . ?>) (?\( . ?\))))) open))
         (either (regexp-opt-charset (list open close)))
         (depth 1))
    (while (and (> depth 0) (re-search-forward either nil 'move))
      (setq depth (if (eq (char-before) close) (1- depth) (1+ depth))))))

(defun flm--syntax-propertize (start end)
  "Mark the verbatim content that begins between START and END."
  (goto-char start)
  (while (and (< (point) end) (re-search-forward flm--verbatim-start end t))
    (let ((command (match-beginning 0))
          (content (or (match-beginning 2) (point)))
          (environment (match-string-no-properties 1)))
      (when (flm--plain-text-p command)
        (if (not environment)
            (flm--skip-delimited (char-before))
          (when (search-forward (format "\\end{%s}" environment) nil 'move)
            (goto-char (match-beginning 0))))
        ;; One character cannot mark both the start and the end.
        (when (> (- (point) content) 1)
          (put-text-property content (1+ content) 'syntax-table (string-to-syntax "|"))
          (put-text-property (1- (point)) (point) 'syntax-table (string-to-syntax "|"))
          (put-text-property command (point) 'syntax-multiline t))))))

;;; Highlighting

(defun flm--next-command (limit)
  "Move after the next command before LIMIT, and return it without its backslash.
The match data give its place.  A command in a comment or in verbatim
content does not count.  The commands `\\begin' and `\\end' are returned
with their argument."
  (let (command)
    (while (and (not command)
                (re-search-forward
                 "\\\\\\(\\(?:begin\\|end\\){[^\\{}%\n]*}\\|[a-zA-Z]+\\|[^a-zA-Z]\\)" limit t))
      (when (flm--plain-text-p (match-beginning 0))
        (setq command (match-string-no-properties 1))))
    command))

(defun flm--math-end (command)
  "Return the command that ends the mathematics that COMMAND starts, or nil."
  (cond ((equal command "(") ")")
        ((equal command "[") "]")
        ((string-match "\\`begin\\({\\(?:equation\\|align\\|gather\\)\\*?}\\)\\'" command)
         (concat "end" (match-string 1 command)))))

(defun flm--match-math (limit)
  "Find the next formula before LIMIT, for font-lock."
  (let (command found)
    (while (and (not found) (setq command (flm--next-command limit)))
      (let ((start (point))
            (end (flm--math-end command))
            next)
        (when end
          (while (and (setq next (flm--next-command limit)) (not (equal next end))))
          (if next
              (setq found (list start (match-beginning 0)))
            (goto-char start)))))
    (when found (set-match-data found))
    found))

(defconst flm--heading "\\(?:\\(?:sub\\)\\{0,2\\}section\\|\\(?:sub\\)?paragraph\\)"
  "The name of a heading command.")

(defun flm--match-title (limit)
  "Find the title of the next heading before LIMIT, for font-lock."
  (let (command found)
    (while (and (not found) (setq command (flm--next-command limit)))
      (when (string-match-p (concat "\\`" flm--heading "\\'") command)
        (save-excursion
          (ignore-errors
            (skip-chars-forward "*")
            (skip-chars-forward " \t\n")
            (when (eq (char-after) ?\[) (forward-sexp))
            (when (eq (char-after) ?{)
              (let ((start (1+ (point))))
                (forward-sexp)
                (setq found (list start (1- (point))))))))))
    (when found
      (goto-char (cadr found))
      (set-match-data found))
    found))

(defun flm--match-front-matter (limit)
  "Find the next key or delimiter of the front matter before LIMIT, for font-lock."
  (let ((end (save-excursion
               (goto-char (point-min))
               (and (looking-at "---[ \t]*\n")
                    (goto-char (match-end 0))
                    (re-search-forward "^---[ \t]*$" nil t)))))
    (and end
         (< (point) end)
         (re-search-forward "^\\(?:[ \t]*\\(?:- +\\)?\\([A-Za-z0-9_-]+\\):\\|\\(---\\)[ \t]*$\\)"
                            (min limit end) t))))

(defconst flm--font-lock-keywords
  `((flm--match-front-matter (1 'font-lock-variable-name-face nil t)
                             (2 'font-lock-preprocessor-face nil t))
    ("\\(\\\\\\(?:begin\\|end\\)\\){\\([^\\{}%\n]*\\)}"
     (1 'font-lock-keyword-face) (2 'font-lock-type-face))
    (,(concat "\\\\" flm--heading "\\>\\*?") 0 'font-lock-keyword-face)
    ("\\\\\\(?:\\([a-zA-Z]+\\)\\|[^a-zA-Z]\\)"
     0 (if (match-beginning 1) 'font-lock-function-name-face 'font-lock-escape-face))
    ("~" 0 'font-lock-escape-face)
    ;; Below the other colors: a formula and a title can contain commands and comments.
    (flm--match-title 0 'flm-heading-face append)
    (flm--match-math 0 'flm-math-face append))
  "The highlighting of `flm-mode', apart from comments and verbatim content.")

(defvar font-lock-beg)
(defvar font-lock-end)

(defun flm--extend-region ()
  "Extend the region that font-lock highlights to whole paragraphs.
A formula and a title can have several lines, but contain no blank line."
  (let ((blank "[ \t]*$")
        (beg font-lock-beg)
        (end font-lock-end))
    (save-excursion
      (goto-char beg)
      (forward-line 0)
      (while (not (or (bobp) (looking-at-p blank))) (forward-line -1))
      (setq font-lock-beg (min beg (point)))
      (goto-char end)
      (unless (bolp) (forward-line 1))
      (while (not (or (eobp) (looking-at-p blank))) (forward-line 1))
      (setq font-lock-end (max end (point))))
    (not (and (= beg font-lock-beg) (= end font-lock-end)))))

(defun flm--syntactic-face (state)
  "Return the face of a comment or verbatim content, with parser state STATE."
  (if (nth 3 state) 'flm-verbatim-face 'font-lock-comment-face))

;;; The mode

;;;###autoload
(define-derived-mode flm-mode text-mode "FLM"
  "Major mode for documents written in FLM."
  (setq-local comment-start "%% "
              comment-start-skip "%%+[ \t]*"
              comment-end ""
              syntax-propertize-function #'flm--syntax-propertize
              font-lock-defaults '(flm--font-lock-keywords
                                   nil nil nil
                                   (font-lock-syntactic-face-function . flm--syntactic-face)))
  (add-hook 'syntax-propertize-extend-region-functions #'syntax-propertize-multiline 'append 'local)
  (add-hook 'font-lock-extend-region-functions #'flm--extend-region 'append 'local))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.flm\\'" . flm-mode))

;;; The language server

(defun flm--server-command (&rest _)
  "Return the command that starts the language server."
  (cons flm-program flm-lsp-arguments))

(defvar eglot-server-programs)
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(flm-mode . flm--server-command)))

(declare-function lsp-register-client "ext:lsp-mode")
(declare-function lsp-stdio-connection "ext:lsp-mode")
(declare-function make-lsp-client "ext:lsp-mode")
(defvar lsp-language-id-configuration)
(with-eval-after-load 'lsp-mode
  (add-to-list 'lsp-language-id-configuration '(flm-mode . "flm"))
  (lsp-register-client
   (make-lsp-client :new-connection (lsp-stdio-connection #'flm--server-command)
                    :major-modes '(flm-mode)
                    :server-id 'flm)))

(provide 'flm-mode)

;;; flm-mode.el ends here
