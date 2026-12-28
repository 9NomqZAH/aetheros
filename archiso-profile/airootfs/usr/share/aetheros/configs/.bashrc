# ~/.bashrc - AetherOS Curated Shell Environment

[[ $- != *i* ]] && return

alias ls='ls --color=auto'
alias grep='grep --color=auto'
alias fetch='aether-fetch'

PS1='\[\e[38;2;122;162;247m\]\u@\h\[\e[0m\] \[\e[38;2;187;154;247m\]\w\[\e[0m\] \[\e[38;2;125;207;255m\]❯\[\e[0m\] '

if [[ -z "${AETHER_FETCH_SHOWN:-}" ]] && command -v aether-fetch >/dev/null 2>&1; then
    export AETHER_FETCH_SHOWN=1
    aether-fetch
fi
