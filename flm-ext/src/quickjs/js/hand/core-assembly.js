// The hand-written part of `flm:core/assembly`, spliced into the generated
// stub `api/core/assembly.js` by `tests/api_surface.rs`:
// `AssemblyDecl.placing_command`, which adds a command that the declaration
// does not list yet, as the Rust builder does.

// @hand method AssemblyDecl.placing_command
  // Mirrors `AssemblyDecl::placing_command`: adds the placing command
  // `command`, written without the backslash. A command that the declaration
  // already lists is not added again.
  placing_command(command) {
    if (!this.placing_commands.includes(command)) {
      this.placing_commands.push(command);
    }
    return this;
  }
