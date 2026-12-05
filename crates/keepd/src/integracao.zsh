# The Keep's shell integration for zsh. The Keep daemon (keepd) writes this
# file beside its socket and starts the zsh of each tab with ZDOTDIR pointing
# here; it is written again whenever it differs, so a change made here is lost.
#
# zsh reads this in place of the person's own .zshenv. ZDOTDIR is given back
# before anything else, so from here on zsh reads their .zshenv, .zprofile,
# .zshrc and .zlogin as it would have without the Keep.
if [[ -n ${KEEP_ZDOTDIR+x} ]]; then
  builtin export ZDOTDIR=$KEEP_ZDOTDIR
  builtin unset KEEP_ZDOTDIR
else
  builtin unset ZDOTDIR
fi

# In a shell someone types into, each command says how it ended, the way
# shell integration says it (OSC 133;D;<code>): the daemon reads it out of the
# tab's output for `keep esperar` and `keep ls --json`. A prompt reached with
# no command run (an empty line, Ctrl+C at the prompt) says nothing. zsh hands
# each hook the command's own status, whatever ran before it in the list.
if [[ -o interactive ]]; then
  typeset -gi __keep_ran=0
  __keep_preexec() { __keep_ran=1 }
  __keep_precmd() {
    builtin local code=$?
    (( __keep_ran )) || builtin return 0
    __keep_ran=0
    builtin printf '\033]133;D;%d\007' $code
  }
  typeset -ga preexec_functions precmd_functions
  preexec_functions+=(__keep_preexec)
  precmd_functions+=(__keep_precmd)
fi

# Their own .zshenv, the first of their files, as zsh would have read it.
if [[ -r ${ZDOTDIR:-$HOME}/.zshenv ]]; then
  builtin source -- ${ZDOTDIR:-$HOME}/.zshenv
fi
