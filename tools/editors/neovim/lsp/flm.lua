-- The language server `flm lsp`. To change it, for instance to pass an option, write in
-- your configuration:
--
--     vim.lsp.config("flm", { cmd = { "flm", "lsp", "--network", "never" } })
return {
  cmd = { "flm", "lsp" },
  filetypes = { "flm" },
}
