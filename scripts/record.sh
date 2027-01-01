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

case "${1:-}" in
    orm-query-lexer) record orm_query_lexer.php tests/data/query_lexer.json ;;
    orm-query-expr) record orm_query_expr.php tests/data/query_expr.json ;;
    orm-models) record orm_models.php tests/data/models.json ;;
    orm-parser-result)
        record orm_parser_result.php tests/data/parser_result.json ;;
    orm-cache-entries)
        record orm_cache_entries.php tests/data/cache_entries.json ;;
    orm-cache-php-files) # composer install --working-dir=oracle first
        record orm_cache_php_files.php tests/data/cache_php_files.json ;;
    orm-query-models)
        record orm_query_models.php tests/data/query_models.json ;;
    *) echo "usage: scripts/record.sh orm-query-lexer|orm-query-expr|orm-models|orm-parser-result|orm-cache-entries|orm-cache-php-files|orm-query-models" >&2; exit 2 ;;
esac
