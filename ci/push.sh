#!/bin/bash
# commit + push: ci/push.sh "mesaj"
git add -A && git commit -qm "$1

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_012b8ePXDwj1NpJp2us82pnC" && git push 2>&1 | tail -1
