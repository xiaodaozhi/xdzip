"""Upload, compare or restore immutable Store snapshots."""
from store_assets import main

if __name__ == '__main__':
    try:
        main()
    except ValueError as exc:
        raise SystemExit(str(exc)) from None
    except Exception as exc:
        raise SystemExit('Store export or R2 operation failed: ' + type(exc).__name__) from None
