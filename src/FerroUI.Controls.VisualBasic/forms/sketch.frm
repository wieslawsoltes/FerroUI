VERSION 5.00
Begin VB.Form Sketch 
   Caption         =   "Sketch"
   ClientHeight    =   4800
   ClientLeft      =   165
   ClientTop       =   735
   ClientWidth     =   7200
   LinkTopic       =   "Form1"
   ScaleHeight     =   4800
   ScaleWidth      =   7200
   StartUpPosition =   2  'CenterScreen
   Begin VB.ComboBox Names 
      Height          =   1035
      Left            =   5400
      Style           =   1  'Simple Combo
      TabIndex        =   9
      Text            =   "Board"
      Top             =   3600
      Width           =   1695
   End
   Begin VB.CheckBox Grid 
      Caption         =   "&Grid"
      Height          =   255
      Left            =   5520
      TabIndex        =   8
      Top             =   2160
      Value           =   1  'Checked
      Width           =   1335
   End
   Begin VB.Timer Clock 
      Interval        =   50
      Left            =   6720
      Top             =   120
   End
   Begin VB.Frame Tools 
      Caption         =   "Tool"
      Height          =   1455
      Left            =   5400
      TabIndex        =   4
      Top             =   600
      Width           =   1695
      Begin VB.OptionButton Tool 
         Caption         =   "&Pen"
         Height          =   255
         Index           =   0
         Left            =   120
         TabIndex        =   5
         Top             =   300
         Value           =   -1  'True
         Width           =   1335
      End
      Begin VB.OptionButton Tool 
         Caption         =   "&Line"
         Height          =   255
         Index           =   1
         Left            =   120
         TabIndex        =   6
         Top             =   660
         Width           =   1335
      End
      Begin VB.OptionButton Tool 
         Caption         =   "&Box"
         Height          =   255
         Index           =   2
         Left            =   120
         TabIndex        =   7
         Top             =   1020
         Width           =   1335
      End
   End
   Begin VB.HScrollBar Thickness 
      Height          =   255
      Left            =   120
      Max             =   20
      Min             =   1
      TabIndex        =   3
      Top             =   4440
      Value           =   2
      Width           =   3855
   End
   Begin VB.CommandButton Clear 
      Caption         =   "&Clear"
      Height          =   375
      Left            =   5520
      TabIndex        =   1
      Top             =   2520
      Width           =   1455
   End
   Begin VB.PictureBox Board 
      AutoRedraw      =   -1  'True
      BackColor       =   &H00FFFFFF&
      Height          =   4215
      Left            =   120
      ScaleHeight     =   277
      ScaleMode       =   3  'Pixel
      ScaleWidth      =   341
      TabIndex        =   0
      Top             =   120
      Width           =   5175
   End
   Begin VB.Shape Lamp 
      BackColor       =   &H0000C000&
      BackStyle       =   1  'Opaque
      BorderColor     =   &H00004000&
      Height          =   255
      Left            =   6840
      Shape           =   3  'Circle
      Top             =   240
      Width           =   255
   End
   Begin VB.Line Edge 
      BorderColor     =   &H80000010&
      BorderWidth     =   2
      X1              =   5400
      X2              =   7080
      Y1              =   3480
      Y2              =   3480
   End
   Begin VB.Label Time 
      Alignment       =   1  'Right Justify
      Caption         =   "0"
      Height          =   255
      Left            =   5400
      TabIndex        =   2
      Top             =   240
      Width           =   1335
   End
   Begin VB.Menu mnuFile 
      Caption         =   "&File"
      Begin VB.Menu mnuClear 
         Caption         =   "&Clear"
         Shortcut        =   ^N
      End
      Begin VB.Menu mnuLine 
         Caption         =   "-"
      End
      Begin VB.Menu mnuExit 
         Caption         =   "E&xit"
      End
   End
   Begin VB.Menu mnuColor 
      Caption         =   "C&olor"
      Begin VB.Menu mnuColors 
         Caption         =   "&Black"
         Checked         =   -1  'True
         Index           =   0
      End
      Begin VB.Menu mnuColors 
         Caption         =   "&Red"
         Index           =   1
      End
      Begin VB.Menu mnuColors 
         Caption         =   "B&lue"
         Index           =   2
      End
   End
End
Attribute VB_Name = "Sketch"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = True
Attribute VB_Exposed = False
Option Explicit

Private startX As Single, startY As Single
Private ticks As Long

Private Sub Form_Load()
    Names.AddItem "Board"
    Names.AddItem "Paper"
    Names.AddItem "Wall"
    Board.ForeColor = vbBlack
    Board.DrawWidth = Thickness.Value
    ShowGrid
End Sub

Private Sub ShowGrid()
    Dim at As Integer, color As Long, width As Integer
    color = Board.ForeColor: width = Board.DrawWidth
    Board.DrawWidth = 1
    For at = 0 To Board.ScaleWidth Step 20
        Board.Line (at, 0)-(at, Board.ScaleHeight), IIf(Grid.Value = vbChecked, RGB(220, 230, 240), Board.BackColor)
    Next
    For at = 0 To Board.ScaleHeight Step 20
        Board.Line (0, at)-Step(Board.ScaleWidth, 0), IIf(Grid.Value = vbChecked, RGB(220, 230, 240), Board.BackColor)
    Next
    Board.CurrentX = 4: Board.CurrentY = 2
    Board.Print "Draw with the left button."
    Board.DrawWidth = width
End Sub

Private Sub Board_MouseDown(Button As Integer, Shift As Integer, X As Single, Y As Single)
    startX = X: startY = Y
    If Button = vbRightButton Then PopupMenu mnuColor
    Debug.Print "down"; Button; X; Y
End Sub

Private Sub Board_MouseMove(Button As Integer, Shift As Integer, X As Single, Y As Single)
    If Button = vbLeftButton And Tool(0).Value Then
        Board.Line (startX, startY)-(X, Y)
        startX = X: startY = Y
    End If
End Sub

Private Sub Board_MouseUp(Button As Integer, Shift As Integer, X As Single, Y As Single)
    If Button <> vbLeftButton Then Exit Sub
    If Tool(1).Value Then Board.Line (startX, startY)-(X, Y)
    If Tool(2).Value Then Board.Line (startX, startY)-(X, Y), , B
End Sub

Private Sub Clear_Click()
    Board.Cls
    ShowGrid
    Debug.Print "clear"
End Sub

Private Sub Grid_Click()
    ShowGrid
End Sub

Private Sub mnuClear_Click()
    Clear_Click
End Sub

Private Sub mnuColors_Click(Index As Integer)
    Dim one As Integer
    For one = 0 To 2
        mnuColors(one).Checked = (one = Index)
    Next
    Board.ForeColor = Choose(Index + 1, vbBlack, vbRed, vbBlue)
    Debug.Print "color"; Index
End Sub

Private Sub mnuExit_Click()
    Unload Me
End Sub

Private Sub Thickness_Change()
    Board.DrawWidth = Thickness.Value
End Sub

Private Sub Clock_Timer()
    ticks = ticks + 1
    Time.Caption = ticks
    Lamp.BackColor = IIf(ticks Mod 2 = 0, &HC000&, &H8000&)
End Sub

Private Sub Form_Unload(Cancel As Integer)
    Debug.Print "unload"
End Sub
