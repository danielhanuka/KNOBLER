# Vendored CodeMirror 6

`codemirror.js` is the T34-chosen editor, bundled offline (MIT only). Rebuild: copy `entry.js` and `package-lock.json` plus the T34 `package.json` to an empty directory, run `npm ci --ignore-scripts`, then `npx esbuild entry.js --bundle --format=esm --minify --legal-comments=none --outfile=codemirror.js`. Versions: @codemirror/state 6.7.6, view 6.38.6, commands 6.10.0, esbuild 0.25.12. Notices in `THIRD-PARTY-NOTICES.txt`.
