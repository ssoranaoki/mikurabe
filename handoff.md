# handoff

## 現在の状況（2026-12-06）
- **v0.2.0 リリース済み**: rpm を作り直し、ユーザーが dnf で入れた
  - v0.1 MVP: 3×3 などのグリッドで同期ズーム・移動、1:1、←→で送る、サムネイルの帯、D&D・フォルダで開く、1枚表示
  - v0.2 ComfyUI 候補選び: i キーの情報欄（シード・プロンプト・モデル）、s・x の★・×（mikurabe-marks.json）、主メニューから★を starred/ へ移す
- 設計: docs/design.md（全体）・docs/mvp.md（v0.1）・docs/v0.2.md（v0.2 と未決事項）
- rpm の作り直し: scripts/build-rpm.sh（Dots の版づくりで動かす）→ `sudo dnf install ~/rpmbuild/RPMS/x86_64/mikurabe-<版>-1.*.rpm`
- ▶ は docs/samples/ksampler を scratch/ に写して開く（starred/ へ移す機能で元を動かさないため。scratch/ は .gitignore 済み）
- docs/samples/ksampler の PNG 3枚は git に入れた（▶ と実物テストが PNG の中のシード・プロンプトを読むので、JPEG にしない）。見本画像 docs/mockups/ は 2026-12-06 に消した

## 次にやること
- 次の方針をユーザーが選ぶ: しばらく使って困りごとを集める／v0.3（編集前後の比較など）／気になる点の直し

## 保留中の判断
- 気になる点: 移したあとズームが Fit に戻る、starred/ の中で移すと starred/starred/ ができる、帯の画像読み込みが窓のスレッド
- docs/design.md・docs/v0.2.md の未決事項
- 「感じてほしいこと」の1行（案:「4枚が1枚の写真のように一緒に動く」）
- metainfo の URL は https://github.com/ssoranaoki/mikurabe を仮置き。COPR に出す前に vendor のライセンス表記を足す
