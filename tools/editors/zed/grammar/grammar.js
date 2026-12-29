// The Tree-sitter grammar of FLM documents, for highlighting. It describes the syntax under
// the default parsing settings: comments start with `%%`, and `$` is an ordinary character.
//
// It knows by name only the commands whose content is not read as FLM (the verbatim commands)
// and the headings. Every other command is a `command`, and its arguments are not told apart
// from the text that follows, because this depends on the declaration of the command.

module.exports = grammar({
  name: 'flm',

  // Whitespace is part of the text.
  extras: () => [],

  externals: $ => [
    $.fence,              // a line `---`, without its line break
    $.front_matter_body,  // the lines up to the next such line
    $._verbatimtext_body, // the text up to `\end{verbatimtext}`
    $._verbatimcode_body, // the text up to `\end{verbatimcode}`
    $.verbatim,           // the argument of a verbatim command, with its two delimiters
    $._verbatim_no_bracket, // the same, where a `[` starts the optional argument `[lang]`
    $._error_recovery,    // never used in a rule: valid only while the parser recovers from an error
  ],

  rules: {
    document: $ => seq(optional($.front_matter), repeat($._item)),

    front_matter: $ => seq($.fence, optional($.front_matter_body), $.fence),

    _item: $ => choice(
      $.comment,
      $.heading,
      $.environment,
      $.verbatim_environment,
      $.verbatim_macro,
      $.inline_math,
      $.display_math,
      $.group,
      $.command,
      $.nonbreaking_space,
      $.text,
    ),

    comment: () => /%%[^\r\n]*/,
    nonbreaking_space: () => '~',
    text: () => choice(/[^\\{}%~]+/, '%'),
    // Before `command`: of two rules that match the same text, the first is used.
    heading_command: () => /\\((sub){0,2}section|(sub)?paragraph)\*?/,
    command: () => /\\([A-Za-z]+|[^A-Za-z])/,

    group: $ => seq('{', repeat($._item), '}'),
    inline_math: $ => seq('\\(', repeat($._item), '\\)'),
    display_math: $ => seq('\\[', repeat($._item), '\\]'),

    heading: $ => prec.right(seq(
      $.heading_command,
      optional($._space),
      optional($.options),
      optional(seq('{', optional($.title), '}')),
    )),
    title: $ => repeat1($._item),
    options: $ => seq(
      token(prec(1, '[')),
      repeat(choice($.group, $.command, $.comment, alias(/[^\\{}%\]]+/, $.text))),
      ']',
    ),
    // It takes precedence over a text that starts with spaces.
    _space: () => token(prec(1, /[ \t\r\n]+/)),

    environment: $ => seq($.begin, repeat($._item), $.end),
    begin: $ => seq('\\begin', '{', $.environment_name, '}'),
    end: $ => seq('\\end', '{', $.environment_name, '}'),
    environment_name: () => /[^\\{}%\r\n]+/,

    verbatim_environment: $ => choice(
      seq(
        alias($._begin_verbatimtext, $.begin),
        optional(alias($._verbatimtext_body, $.verbatim_body)),
        $.end,
      ),
      seq(
        alias($._begin_verbatimcode, $.begin),
        optional(alias($._verbatimcode_body, $.verbatim_body)),
        $.end,
      ),
    ),
    _begin_verbatimtext: $ => seq('\\begin', '{', alias('verbatimtext', $.environment_name), '}'),
    _begin_verbatimcode: $ => seq('\\begin', '{', alias('verbatimcode', $.environment_name), '}'),

    verbatim_macro: $ => choice(
      seq(alias('\\verbtext', $.verbatim_command), $.verbatim),
      seq(
        alias(choice('\\verbcode', '\\verba'), $.verbatim_command),
        choice(seq($.language, $.verbatim), alias($._verbatim_no_bracket, $.verbatim)),
      ),
    ),
    language: () => token(prec(1, /\[[^\]\r\n]*\]/)),
  },
});
