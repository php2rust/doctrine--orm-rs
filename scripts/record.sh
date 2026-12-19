#!/usr/bin/env bash
# Record test vectors from real PHP and the Doctrine packages (the oracle in
# oracle/, Docker) into tests/data/.
#
#   scripts/record.sh TARGET           targets are added with their recorders
#
# Run scripts/fetch-upstream.sh first: the recorders load the packages and
# their tests from upstream/doctrine/<package>.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export MSYS_NO_PATHCONV=1

if [[ ! -d upstream/doctrine/orm ]]; then
    echo "upstream/ is not fetched: run scripts/fetch-upstream.sh" >&2
    exit 1
fi

oracle() { docker compose -f oracle/compose.yaml run --rm -T php "$@"; }

# record RECORDER OUT: run RECORDER, check that it wrote JSON, move it to OUT.
record() {
    local recorder=$1 out=$2 tmp
    mkdir -p oracle/out "$(dirname "$out")"
    tmp=$(mktemp -p oracle/out)
    oracle "oracle/recorders/$recorder" > "$tmp"
    python -c 'import json,sys; json.load(open(sys.argv[1], encoding="utf-8"))' "$tmp"
    mv "$tmp" "$out"
    echo "written to $out"
}

# The packages of oracle/composer.json, for the recorders that run an entity
# manager: a Composer install in upstream/oracle-vendor/, made on first use.
install() {
    local vendor=upstream/oracle-vendor dir
    [[ -f $vendor/vendor/autoload.php ]] && return 0
    mkdir -p "$vendor"
    cp oracle/composer.json "$vendor/composer.json"
    # A path Docker can mount, in Git Bash too (`pwd -W`).
    dir=$(cd "$vendor" && { pwd -W 2>/dev/null || pwd; })
    docker run --rm --name oracle-orm-composer -v "$dir:/app" -w /app composer:2 \
        install --no-interaction --no-dev --ignore-platform-reqs >&2
}

case "${1:-}" in
    lazy-ghosts) install; record lazy_ghosts.php tests/data/lazy_ghosts.json ;;
    shadowed-properties)
        install; record shadowed_properties.php tests/data/shadowed_properties.json ;;
    orm-query-lexer) record orm_query_lexer.php tests/data/query_lexer.json ;;
    orm-query-expr) record orm_query_expr.php tests/data/query_expr.json ;;
    orm-models) record orm_models.php tests/data/models.json ;;
    orm-query-models)
        record orm_query_models.php tests/data/query_models.json ;;
    *) echo "usage: scripts/record.sh lazy-ghosts|shadowed-properties|orm-query-lexer|orm-query-expr|orm-models|orm-query-models" >&2; exit 2 ;;
esac
