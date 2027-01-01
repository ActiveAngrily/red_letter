# Nonsecret settings only. The service launcher reads its own DB password.
common_env=("PATH=/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" "HOME=/nonexistent")
while IFS= read -r name; do
  case "$name" in
    *_KEY|*_TOKEN|*_PASSWORD|*SECRET*|RED_LETTER_ADMIN_*|RED_LETTER_CREDENTIAL_STORE) ;;
    RED_LETTER_*) common_env+=("$name=${!name}") ;;
  esac
done < <(compgen -e)
