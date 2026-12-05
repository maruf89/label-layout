---
title: Hidden layers printed on older Macs
author: Marius
date: 2026-12-05
branch: master
cost: { minutes: 1, tokens: 864 }
id: l-0898b37c
scope: repo
status: active
src: agent
---

Turning a layer off in /OCProperties is not enough: the user saw hidden artwork print on older Macs. Because those viewers ignore layer visibility, pdf_tools layers::strip_hidden removes the painting operators inside hidden layers (state ops stay; hidden text uses 3 Tr so later text does not move), and compose and verify_export both apply it. Keep it: byte-for-byte copying of hidden content brings the bug back.
