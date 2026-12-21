# Sprig CLI starters

Run `sprig --help` to see the installed CLI's templates. From a parent folder:

```powershell
sprig new my-studio --template motion-studio
cd my-studio
sprig run
```

- `motion-studio`: CSS transforms and an animation timeline.
- `kinetic`: animated 3D scene, with a Direct3D option used by the Windows example.
- `image-converter`: image import, preview, and conversion.
- `forms`: editable release notes with a preview and editable highlight rows.

Use `sprig new . --template forms` to scaffold in your current directory. Sprig derives a valid Cargo package name without renaming the folder (for example, My Studio becomes my-studio). Use --name my-app to choose the package name explicitly. Unrelated existing files are allowed. If a generated path already exists, Sprig stops without overwriting files. A named destination other than `.` still must be new.

The example starters copy app source and assets, not built executables or benchmark scripts. They use your local Sprig SDK checkout. Set `SPRIG_SDK` or pass `--sdk <checkout>` if your copy is elsewhere. The three example-derived starters are intended for Windows first; Linux support is not assumed.
