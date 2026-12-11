"""Project private original class members without recompiling their Code attributes.

The source JAR is read-only. Outputs belong under ignored local/. Removed members,
synthetic dependency accessors and dependency stubs are explicitly recorded.
"""
from __future__ import annotations

import hashlib
import io
import struct


def u2(value):
    return struct.pack('>H', value)


def u4(value):
    return struct.pack('>I', value)


class ClassFile:
    def __init__(self, data):
        self.source = data
        self.stream = io.BytesIO(data)
        assert self.read(4) == b'\xca\xfe\xba\xbe'
        self.version = self.read(4)
        count = self.short()
        self.pool = [None]
        self.utf = {}
        while len(self.pool) < count:
            tag = self.read(1)[0]
            if tag == 1:
                size = self.short()
                raw = u2(size) + self.read(size)
                self.utf[len(self.pool)] = raw[2:].decode('utf-8', 'replace')
            elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
                raw = self.read(4)
            elif tag in (5, 6):
                raw = self.read(8)
            elif tag in (7, 8, 16, 19, 20):
                raw = self.read(2)
            elif tag == 15:
                raw = self.read(3)
            else:
                raise ValueError(tag)
            self.pool.append(bytes([tag]) + raw)
            if tag in (5, 6):
                self.pool.append(None)
        self.flags, self.this, self.super = self.short(), self.short(), self.short()
        self.interfaces = [self.short() for _ in range(self.short())]
        self.fields = self.members()
        self.methods = self.members()
        self.attributes = self.attrs()
        assert self.stream.tell() == len(data)
        self.retained = []
        self.synthetic = []

    def read(self, size):
        result = self.stream.read(size)
        if len(result) != size:
            raise ValueError('truncated class')
        return result

    def short(self):
        return struct.unpack('>H', self.read(2))[0]

    def attrs(self):
        result = []
        for _ in range(self.short()):
            name = self.short()
            size = struct.unpack('>I', self.read(4))[0]
            result.append((name, self.read(size)))
        return result

    def members(self):
        return [(self.short(), self.short(), self.short(), self.attrs())
                for _ in range(self.short())]

    def add(self, raw):
        try:
            return self.pool.index(raw)
        except ValueError:
            self.pool.append(raw)
            return len(self.pool) - 1

    def text(self, text):
        raw = text.encode()
        idx = self.add(b'\x01' + u2(len(raw)) + raw)
        self.utf[idx] = text
        return idx

    def class_(self, name):
        return self.add(b'\x07' + u2(self.text(name)))

    def ref(self, tag, owner, name, descriptor):
        pair = self.add(b'\x0c' + u2(self.text(name)) + u2(self.text(descriptor)))
        return self.add(bytes([tag]) + u2(self.class_(owner)) + u2(pair))

    def name(self):
        return self.utf[struct.unpack('>H', self.pool[self.this][1:])[0]]

    def retain(self, methods, fields=None):
        chosen = []
        for member in self.methods:
            name, desc = self.utf[member[1]], self.utf[member[2]]
            if name in methods or (name, desc) in methods:
                chosen.append(member)
                for attr, payload in member[3]:
                    if self.utf[attr] == 'Code':
                        self.retained.append({'name': name, 'descriptor': desc,
                            'codeAttributeSha256': hashlib.sha256(payload).hexdigest()})
        self.methods = chosen
        if fields is not None:
            self.fields = [m for m in self.fields if self.utf[m[1]] in fields]
        return self

    def add_field(self, name, descriptor, flags=1):
        self.fields.append((flags, self.text(name), self.text(descriptor), []))

    def add_method(self, name, descriptor, code, stack=2, locals_=1, flags=1, nested=()):
        payload = u2(stack) + u2(locals_) + u4(len(code)) + code + u2(0) + self.pack_attrs(nested)
        self.methods = [m for m in self.methods if not
            (self.utf[m[1]] == name and self.utf[m[2]] == descriptor)]
        self.methods.append((flags, self.text(name), self.text(descriptor),
                             [(self.text('Code'), payload)]))
        self.synthetic.append({'name': name, 'descriptor': descriptor,
                               'reason': 'explicit harness accessor/dependency stub'})

    def code(self, name, descriptor):
        for member in self.methods:
            if self.utf[member[1]] == name and self.utf[member[2]] == descriptor:
                for attr, payload in member[3]:
                    if self.utf[attr] == 'Code':
                        size=struct.unpack('>I',payload[4:8])[0]
                        return payload[8:8+size]
        raise KeyError((name,descriptor))

    def rename(self, name):
        original=self.name()
        self.pool[self.this]=b'\x07'+u2(self.text(name))
        self.synthetic.append({'renamedClassFrom':original,'renamedClassTo':name,
            'reason':'isolate original GameTime methods from BaseAction controlled-clock dependency'})

    def default_ctor(self):
        ref = self.ref(10, 'java/lang/Object', '<init>', '()V')
        self.add_method('<init>', '()V', b'\x2a\xb7' + u2(ref) + b'\xb1')

    @staticmethod
    def pack_attrs(attrs):
        return u2(len(attrs)) + b''.join(u2(n) + u4(len(p)) + p for n, p in attrs)

    def pack_members(self, members):
        return u2(len(members)) + b''.join(u2(f) + u2(n) + u2(d) + self.pack_attrs(a)
                                          for f, n, d, a in members)

    def output(self):
        attrs = [(n, p) for n, p in self.attributes if self.utf[n] not in
                 ('NestHost', 'NestMembers', 'InnerClasses')]
        return (b'\xca\xfe\xba\xbe' + self.version + u2(len(self.pool)) +
                b''.join(p for p in self.pool if p is not None) +
                u2(self.flags & ~0x400) + u2(self.this) + u2(self.super) +
                u2(len(self.interfaces)) + b''.join(u2(i) for i in self.interfaces) +
                self.pack_members(self.fields) + self.pack_members(self.methods) +
                self.pack_attrs(attrs))

    def manifest(self, output):
        projected=ClassFile(output)
        actual={}
        for member in projected.methods:
            for attr,payload in member[3]:
                if projected.utf[attr]=='Code':
                    actual[(projected.utf[member[1]],projected.utf[member[2]])]=hashlib.sha256(payload).hexdigest()
        for entry in self.retained:
            assert actual[(entry['name'],entry['descriptor'])]==entry['codeAttributeSha256'],entry
        return {'class': self.name(), 'originalClassSha256': hashlib.sha256(self.source).hexdigest(),
                'projectedClassSha256': hashlib.sha256(output).hexdigest(),
                'originalCodeAttributesRetained': self.retained,
                'retainedCodeAttributesVerified': True,
                'syntheticMethods': self.synthetic,
                'constantPoolPolicy': 'Original entries and indexes retained; accessors append entries only'}
