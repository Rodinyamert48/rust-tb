#!/bin/bash
# Kullanim: ci/fetch.sh <workflow.yml> <cikti-klasoru> : HEAD icin calismayi bekler, gunlukleri ve goruntuleri cikarir.
R=repos/Rodinyamert48/rust-tb; SHA=$(git rev-parse HEAD); O=$2; mkdir -p "$O"
for i in $(seq 1 110); do
  s=$(gh api "$R/actions/workflows/$1/runs?per_page=5" --jq ".workflow_runs[]|select(.head_sha==\"$SHA\")|\"\(.status) \(.id)\"" 2>/dev/null | head -1)
  [[ $s == completed* ]] && break; sleep 10
done
id=${s#* }
gh api "$R/actions/runs/$id/jobs" --jq '.jobs[]|select(.conclusion!="skipped")|"\(.id)\t\(.name)\t\(.conclusion)\t\([.steps[]|select(.conclusion=="failure")|.name])"' | while IFS=$'\t' read -r j n c f; do
  k=$(echo "$n" | tr -c 'A-Za-z0-9\n' _); echo "== $k $c $f"
  gh api "$R/actions/jobs/$j/logs" > "$O/$k.log"
  python3 - "$O" "$k" <<'P'
import sys,base64,re
o,k=sys.argv[1:]; cur=None; buf=[]; out=[]
for l in open(f"{o}/{k}.log",encoding="utf-8-sig",errors="replace"):
    l=re.sub(r"^\S+Z ","",l.rstrip("\n\r"))
    if l.startswith("@@IMG "): cur=l[6:]; buf=[]
    elif l.startswith("@@D "): buf.append(l[4:])
    elif l=="@@END":
        open(f"{o}/{k}-{cur}.jpg","wb").write(base64.b64decode("".join(buf))); out.append(f"[img {cur}]")
    else: out.append(l)
open(f"{o}/{k}.txt","w").write("\n".join(out))
P
done
ls "$O"
