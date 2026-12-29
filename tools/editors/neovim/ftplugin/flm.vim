" The settings of a buffer that holds an FLM document.
if exists('b:did_ftplugin')
  finish
endif
let b:did_ftplugin = 1

setlocal commentstring=%%\ %s
setlocal comments=:%%
setlocal linebreak
let b:undo_ftplugin = 'setlocal commentstring< comments< linebreak<'
