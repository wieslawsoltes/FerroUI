# NOTICE

## WinUI

`AnimatedVisualPlayer`, `AnimatedIcon`, `AnimatedIconSource` and the animated visual source
interfaces follow the public contract and the behaviour of the controls of the WinUI project
(<https://github.com/microsoft/microsoft-ui-xaml>, commit
`7e4b0c2096be402f51cc8f7d203ebf67cff183d0`), MIT License, Copyright (c) Microsoft Corporation.

The modules under `visuals/` are ports of the animated visuals WinUI ships
(`controls/dev/AnimatedIcon/AnimatedVisuals/*.cpp` and `.h`, and
`controls/dev/ProgressRing/AnimatedVisuals/*.cpp` and `.h` of the same commit): the composition
trees, animations and markers of the code LottieGen generated for them, written as Rust by
`scripts/animated-visuals/port_lottiegen.py`.

```
MIT License

Copyright (c) Microsoft Corporation. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
