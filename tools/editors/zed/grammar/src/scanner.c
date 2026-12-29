// The parts of the FLM grammar that a regular expression cannot recognize: the front matter,
// and the content of the verbatim commands and environments.

#include "tree_sitter/parser.h"

enum TokenType {
  FENCE,
  FRONT_MATTER_BODY,
  VERBATIMTEXT_BODY,
  VERBATIMCODE_BODY,
  VERBATIM,
  VERBATIM_NO_BRACKET,
  ERROR_RECOVERY,
};

void *tree_sitter_flm_external_scanner_create(void) { return 0; }
void tree_sitter_flm_external_scanner_destroy(void *payload) { (void)payload; }
unsigned tree_sitter_flm_external_scanner_serialize(void *payload, char *buffer) {
  (void)payload;
  (void)buffer;
  return 0;
}
void tree_sitter_flm_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
  (void)payload;
  (void)buffer;
  (void)length;
}

static void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static bool at_line_end(TSLexer *lexer) {
  return lexer->lookahead == '\n' || lexer->lookahead == '\r' || lexer->eof(lexer);
}

// Reads `---` and the spaces after it, up to the end of the line. Returns whether the line,
// from its first character on, consists of nothing else.
static bool read_fence(TSLexer *lexer) {
  for (int i = 0; i < 3; i++) {
    if (lexer->lookahead != '-') return false;
    advance(lexer);
  }
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t') advance(lexer);
  return at_line_end(lexer);
}

static bool scan_fence(TSLexer *lexer) {
  if (lexer->get_column(lexer) != 0 || !read_fence(lexer)) return false;
  lexer->mark_end(lexer);
  lexer->result_symbol = FENCE;
  return true;
}

// Reads from the end of the opening line of the front matter up to its closing line.
static bool scan_front_matter_body(TSLexer *lexer) {
  while (!lexer->eof(lexer)) {
    while (!at_line_end(lexer)) advance(lexer);
    if (lexer->lookahead == '\r') advance(lexer);
    if (lexer->lookahead == '\n') advance(lexer);
    lexer->mark_end(lexer);
    if (read_fence(lexer)) break;
  }
  if (lexer->eof(lexer)) lexer->mark_end(lexer);
  lexer->result_symbol = FRONT_MATTER_BODY;
  return true;
}

// Reads up to `end`, or up to the end of the document. Returns whether there is any text.
static bool scan_up_to(TSLexer *lexer, const char *end, enum TokenType symbol) {
  bool any = false;
  lexer->result_symbol = symbol;
  while (!lexer->eof(lexer)) {
    lexer->mark_end(lexer);
    const char *c = end;
    while (*c && lexer->lookahead == *c) {
      advance(lexer);
      c++;
    }
    if (!*c) return any;
    // `end` contains its first character `\` only once: the search goes on from here.
    if (c == end) advance(lexer);
    any = true;
  }
  lexer->mark_end(lexer);
  return any;
}

static bool scan_verbatim(TSLexer *lexer, enum TokenType symbol) {
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\n' ||
         lexer->lookahead == '\r') {
    lexer->advance(lexer, true);
  }
  if (lexer->eof(lexer)) return false;
  if (symbol == VERBATIM_NO_BRACKET && lexer->lookahead == '[') return false;
  int32_t open = lexer->lookahead;
  int32_t close = open == '{' ? '}' : open == '[' ? ']' : open == '<' ? '>' : open == '(' ? ')' : open;
  advance(lexer);
  for (unsigned depth = 1; depth > 0 && !lexer->eof(lexer);) {
    if (lexer->lookahead == close) {
      depth--;
    } else if (lexer->lookahead == open) {
      depth++;
    }
    advance(lexer);
  }
  lexer->mark_end(lexer);
  lexer->result_symbol = symbol;
  return true;
}

bool tree_sitter_flm_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid) {
  (void)payload;
  if (valid[ERROR_RECOVERY]) return false;
  if (valid[FRONT_MATTER_BODY]) return scan_front_matter_body(lexer);
  if (valid[FENCE]) return scan_fence(lexer);
  if (valid[VERBATIMTEXT_BODY]) return scan_up_to(lexer, "\\end{verbatimtext}", VERBATIMTEXT_BODY);
  if (valid[VERBATIMCODE_BODY]) return scan_up_to(lexer, "\\end{verbatimcode}", VERBATIMCODE_BODY);
  if (valid[VERBATIM]) return scan_verbatim(lexer, VERBATIM);
  if (valid[VERBATIM_NO_BRACKET]) return scan_verbatim(lexer, VERBATIM_NO_BRACKET);
  return false;
}
