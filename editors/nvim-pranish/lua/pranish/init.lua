local M = {}

function M.setup(opts)
  opts = opts or {}
  local bin = opts.pranish_bin or "pranish"

  vim.api.nvim_create_user_command("PranishRun", function()
    vim.cmd("split | terminal " .. bin .. " run " .. vim.fn.shellescape(vim.fn.expand("%")))
  end, {})

  vim.api.nvim_create_user_command("PranishTest", function()
    vim.cmd("split | terminal " .. bin .. " test " .. vim.fn.shellescape(vim.fn.expand("%")))
  end, {})

  vim.api.nvim_create_user_command("PranishCheck", function()
    vim.cmd("split | terminal " .. bin .. " check " .. vim.fn.shellescape(vim.fn.expand("%")))
  end, {})

  vim.api.nvim_create_user_command("PranishFmt", function()
    vim.fn.system({ bin, "fmt", vim.fn.expand("%") })
    vim.cmd("edit!")
  end, {})
end

return M
