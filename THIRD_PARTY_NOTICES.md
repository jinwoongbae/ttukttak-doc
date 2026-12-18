# Third-party notices

뚝딱문서에 함께 들어 있는 다른 사람의 자료와 그 라이선스입니다.

## 한자 사전 (libhangul)

`src/hanja.txt`(한자의 뜻과 순서)와 `src/hanja_words.txt.gz`(한자 낱말)는 libhangul의
`data/hanja/hanja.txt`에서 만들었습니다: https://github.com/libhangul/libhangul

```
Copyright (c) 2005,2006 Choe Hwanjin
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the author nor the names of its contributors
   may be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

## Unicode Character Database (Unihan)

어떤 한자를 넣을지(KS X 1001)와 한글 읽기는 Unicode의 Unihan 자료에서 가져왔습니다.

```
Copyright © 1991-2026 Unicode, Inc.
Distributed under the Unicode License: https://www.unicode.org/license.txt
```

## 영한 낱말 (kengdic)

`src/en_ko.txt.gz`(영어 낱말 → 한국어 낱말)는 kengdic에서 만들었습니다:
https://github.com/garfieldnate/kengdic (Joe Speigle 외, ezcorean.com 사용자들이 모은 사전).

kengdic은 MPL 2.0 또는 LGPL 2.0 이상 중 하나를 골라 쓸 수 있게 배포되며(README),
저장소의 datapackage.json에는 CC-BY-SA 3.0도 적혀 있습니다. 뚝딱문서는 LGPL 2.0 이상 조건으로 씁니다.
바꾼 내용: 띄어쓰기 없는 한글 낱말만 남기고, 영어 뜻으로 찾도록 뒤집었으며, 흔한 낱말을 먼저 두었습니다
(`scripts/make_english.py`). 원본: https://github.com/garfieldnate/kengdic/blob/master/kengdic.tsv
