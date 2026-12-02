#!/bin/bash

pi \
    --no-skills \
    --no-extensions \
    --no-mcp \
    --no-context-files \
    --no-prompt-templates @AGENTS.md "$@"
