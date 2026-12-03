#!/bin/bash

pi \
    --no-skills \
    --no-extensions \
    --no-mcp \
    --no-context-files \
    --skill ./.agents/skills \
    -e ./.pi/extensions/rtk.ts \
    --no-prompt-templates @AGENTS.md "$@"
