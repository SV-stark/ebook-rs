---
title: Readium LCP DRM & Font Deobfuscation
description: Readium Licensed Content Protection and font decryption.
---

- **Readium LCP**: Parses `META-INF/license.lcpl` and `META-INF/encryption.xml` (`LcpEncryptionMap`), validates passphrases (`key_check`) and expiration constraints, and transparently decrypts AES-256-CBC + raw DEFLATE (`<Compression Method="8">`) streams via `LcpDecryptor::decrypt_resource` and `Book::from_file_with_passphrase`.
- **Font Deobfuscation**: Supports both IDPF (`http://www.idpf.org/2008/embedding`) and Adobe (`http://ns.adobe.com/pdf/enc#rc`) algorithm decryption keys in `Book::get_resource_bytes` and CSS inlining, with percent-decoded `CipherReference` URIs and `unique-identifier` matching.
