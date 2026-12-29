" The highlighting of FLM documents, for Vim and Neovim. It describes the syntax under the
" default parsing settings: comments start with `%%`, and `$` is an ordinary character.
if exists('b:current_syntax')
  finish
endif

syntax include @flmYaml syntax/yaml.vim
unlet! b:current_syntax

syntax spell toplevel
syntax sync fromstart

" Of the items that match at the same place, Vim uses the last one defined.
syntax match flmCommand /\\\a\+/
syntax match flmEscape /\\\A\|\~/
syntax region flmGroup matchgroup=flmDelimiter start=/{/ end=/}/ transparent
syntax match flmComment /%%.*$/ contains=@Spell

syntax match flmEnvironment /\\\%(begin\|end\){[^\\{}%]*}/ contains=flmBeginEnd,flmEnvironmentName
syntax match flmBeginEnd /\\\%(begin\|end\)/ contained
syntax match flmEnvironmentName /{\zs[^\\{}%]*\ze}/ contained

syntax cluster flmContent contains=flmCommand,flmEscape,flmGroup,flmComment,flmEnvironment,flmMath,flmVerbatim,flmVerbatimCommand

" Mathematics
syntax region flmMath matchgroup=flmMathDelimiter start=/\\(/ end=/\\)/ contains=@flmContent,@NoSpell
syntax region flmMath matchgroup=flmMathDelimiter start=/\\\[/ end=/\\\]/ contains=@flmContent,@NoSpell
syntax region flmMath matchgroup=flmBeginEnd start=/\\begin{\z(\%(equation\|align\|gather\)\*\?\)}/ end=/\\end{\z1}/ contains=@flmContent,@NoSpell

" Headings. A title contains no blank line: one ends a title whose brace is missing.
syntax match flmHeading /\\\%(\%(sub\)\{0,2}section\|\%(sub\)\?paragraph\)\a\@!\*\?/ nextgroup=flmHeadingOptions,flmTitle skipwhite skipempty
syntax region flmHeadingOptions matchgroup=flmDelimiter start=/\[/ end=/\]/ contained contains=@flmContent nextgroup=flmTitle
syntax region flmTitle matchgroup=flmDelimiter start=/{/ end=/}/ end=/^\s*$/ contained contains=@flmContent,@Spell

" Verbatim content
syntax region flmVerbatim matchgroup=flmBeginEnd start=/\\begin{\z(verbatimtext\|verbatimcode\)}/ end=/\\end{\z1}/ contains=@NoSpell
syntax match flmVerbatimCommand /\\verbtext\a\@!/ nextgroup=@flmVerbatimArgument skipwhite skipempty
syntax match flmVerbatimCommand /\\\%(verbcode\|verba\)\a\@!\%(\[[^]]*\]\)\?/ nextgroup=@flmVerbatimArgument skipwhite skipempty
syntax cluster flmVerbatimArgument contains=flmVerbatimSame,flmVerbatimBraces,flmVerbatimBrackets,flmVerbatimAngles,flmVerbatimParentheses
syntax region flmVerbatimSame start=/\z([^[:space:]{[<(]\)/ end=/\z1/ contained contains=@NoSpell
syntax region flmVerbatimBraces start=/{/ end=/}/ contained contains=flmVerbatimBraces,@NoSpell
syntax region flmVerbatimBrackets start=/\[/ end=/\]/ contained contains=flmVerbatimBrackets,@NoSpell
syntax region flmVerbatimAngles start=/</ end=/>/ contained contains=flmVerbatimAngles,@NoSpell
syntax region flmVerbatimParentheses start=/(/ end=/)/ contained contains=flmVerbatimParentheses,@NoSpell

syntax region flmFrontMatter matchgroup=flmFence start=/\%^---\s*$/ end=/^---\s*$/ contains=@flmYaml keepend

highlight default link flmComment Comment
highlight default link flmCommand Function
highlight default link flmEscape SpecialChar
highlight default link flmDelimiter Delimiter
highlight default link flmBeginEnd Keyword
highlight default link flmEnvironmentName Type
highlight default link flmMath Special
highlight default link flmMathDelimiter Delimiter
highlight default link flmHeading Keyword
highlight default link flmTitle Title
highlight default link flmVerbatimCommand Function
highlight default link flmVerbatim String
highlight default link flmVerbatimSame String
highlight default link flmVerbatimBraces String
highlight default link flmVerbatimBrackets String
highlight default link flmVerbatimAngles String
highlight default link flmVerbatimParentheses String
highlight default link flmFence PreProc

let b:current_syntax = 'flm'
