#!/usr/bin/env python3
"""Entry point for `python3 -m tui`."""

from tui.app import FitBeingTUI


def main() -> None:
    app = FitBeingTUI()
    app.run()


if __name__ == "__main__":
    main()
