# Git hooks and Claude Code hooks can start with a short PATH. Finds cargo and the other tools.
for folder in /opt/homebrew/bin /opt/homebrew/opt/rustup/bin "$HOME/.cargo/bin"; do
  case ":$PATH:" in
    *":$folder:"*) ;;
    *) [ -d "$folder" ] && PATH="$PATH:$folder" ;;
  esac
done
export PATH
