# handoff

## 現在の状況（2026-12-06）
- **v0.2.0 リリース済み**: rpm を作り直し、ユーザーが dnf で入れた
  - v0.1 MVP: 3×3 などのグリッドで同期ズーム・移動、1:1、←→で送る、サムネイルの帯、D&D・フォルダで開く、1枚表示
  - v0.2 ComfyUI 候補選び: i キーの情報欄（シード・プロンプト・モデル）、s・x の★・×（mikurabe-marks.json）、主メニューから★を starred/ へ移す
- 設計: docs/design.md（全体）・docs/mvp.md（v0.1）・docs/v0.2.md（v0.2 と未決事項）
- rpm の作り直し: scripts/build-rpm.sh（Dots の版づくりで動かす）→ `sudo dnf install ~/rpmbuild/RPMS/x86_64/mikurabe-<版>-1.*.rpm`
- ▶ は docs/samples/ksampler を scratch/ に写して開く（starred/ へ移す機能で元を動かさないため。scratch/ は .gitignore 済み）

## 次にやること
- 次の方針をユーザーが選ぶ: しばらく使って困りごとを集める／v0.3（編集前後の比較など）／気になる点の直し

## 保留中の判断
- 気になる点: 移したあとズームが Fit に戻る、starred/ の中で移すと starred/starred/ ができる、帯の画像読み込みが窓のスレッド
- docs/design.md・docs/v0.2.md の未決事項
- 「感じてほしいこと」の1行（案:「4枚が1枚の写真のように一緒に動く」）
- docs/mockups/*.png（約22MB）と docs/samples/ をまだコミットしていない（git に入れるか、JPEG に縮めるか未決）
  - 見本の元画像は Comfy Cloud の get_output で取り直せる:
    01 912c6c56-bd4f-4ac6-adf8-781e37b4b898 / 02 7f76e6b4-e78b-40f0-94ff-91ba3c7e8cb0 / 03 be2537f8-3605-4e47-8c2d-8d966ae4a996
    04 9bfe071a-fa15-4902-957f-ca25a21977bf / 05 71db3b72-23cd-46b4-92f6-fb52f1ff4c74 / 06 81d6ecb4-20f1-4b85-b46b-5441fb5fb96c
    07 f3565ae0-72e4-4e28-aff2-848080f14081 / 08 d879afd6-a1ec-48a5-a53e-a1297c1a6989 / 09 422a2677-41f8-40b5-8865-20741f60a30d
- metainfo の URL は https://github.com/ssoranaoki/mikurabe を仮置き。COPR に出す前に vendor のライセンス表記を足す
