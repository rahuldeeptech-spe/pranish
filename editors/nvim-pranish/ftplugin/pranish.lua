vim.bo.commentstring = "// %s"
vim.bo.shiftwidth = 2
vim.bo.tabstop = 2
vim.bo.expandtab = true

if vim.fn.executable("pranish") == 1 then
  vim.lsp.start({
    name = "pranish-lsp",
    cmd = { "pranish", "lsp" },
    root_dir = vim.fs.dirname(vim.fs.find({ "pranish.toml", ".git" }, { upward = true })[1] or vim.api.nvim_buf_get_name(0)),
  })
end
