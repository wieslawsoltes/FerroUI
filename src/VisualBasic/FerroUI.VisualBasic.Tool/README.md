# ferroui-vb

The command line compiler of Visual Basic for FerroUI. It reads projects of Visual Basic 6 (`.vbp`
with `.bas`, `.cls` and `.frm` files), single modules, and the macros of Office files (`.xlsm`,
`.docm`, `.pptm`, `.xls`, `.doc` and `vbaProject.bin`).

| Command | What it does |
|---|---|
| `ferroui-vb check Project1.vbp` | compiles, and tells every mistake with its file and line |
| `ferroui-vb run Module1.bas -- arguments` | runs a program, from `Sub Main` or from the procedure in `--start` |
| `ferroui-vb build Project1.vbp -o Example` | makes an executable that needs nothing else |
| `ferroui-vb list Book1.xlsm` | shows the modules, the procedures and the references |
| `ferroui-vb extract Book1.xlsm folder` | writes the modules as files, with a `.vbp` file |
| `ferroui-vb pack folder/VBAProject.vbp -o Book2.xlsm --into Book1.xlsx` | puts modules into an Office file |
| `ferroui-vb format Module1.bas` | writes the lines as the editor of Office does |

Macros of Office files are only read: `run` starts them only when it is asked to, and the objects
of the applications are in the editors of FerroUI and not here.
