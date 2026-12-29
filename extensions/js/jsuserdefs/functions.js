// The functions that the settings of `jsuserdefs` hold: each is a snippet, a
// text that holds one JavaScript expression whose value is a function.
import { chars_text, read_chars } from "flm:lang/text";
import { Nodes } from "flm:techy/node";

// The names that a snippet finds in its scope beside the globals of
// JavaScript, since a snippet cannot import them.
const SCOPE = { Nodes, chars_text, read_chars };

// The function that `snippet` (the value of a setting) holds: `{ func }`, or
// `{ problem }`, the condition that the value violates, a text that follows
// `the value of … is invalid: `.
//
// The snippet is compiled by `Function`, whose code sees the globals and
// `SCOPE` alone, and none of the names of this module. The line break after
// the snippet ends a comment on its last line.
export function read_function(snippet) {
  if (typeof snippet !== "string") {
    return { problem: `must be a text with the JavaScript code of a function, not ‘${JSON.stringify(snippet)}’` };
  }
  let evaluate, func;
  try {
    evaluate = new Function(...Object.keys(SCOPE), `"use strict"; return (${snippet}\n);`);
  } catch (error) {
    return { problem: `must be a valid JavaScript expression: ${error}` };
  }
  try {
    func = evaluate(...Object.values(SCOPE));
  } catch (error) {
    return { problem: `must be a JavaScript expression that evaluates without an error: ${error}` };
  }
  if (typeof func !== "function") {
    return { problem: `must be the JavaScript code of a function, not of a value of type ‘${func === null ? "null" : typeof func}’` };
  }
  return { func };
}
