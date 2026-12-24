"""Kataron contracts embedded in Perl, using Perl's own lexical states."""

from pygments.lexer import bygroups, inherit, words
from pygments.lexers.perl import PerlLexer
from pygments.token import Keyword, Name, Operator, Whitespace


class KataronLexer(PerlLexer):
    name = 'Kataron'
    url = 'https://github.com/cwd-k2/typist'
    aliases = ['kataron']
    filenames = []

    tokens = {
        'root': [
            (r'(sub)(\s+)([a-zA-Z_]\w*)(?=[<\[(])',
             bygroups(Keyword.Declaration, Whitespace, Name.Function)),
            (words(('def', 'data', 'impl', 'where'), suffix=r'\b'), Keyword.Declaration),
            (words(('match', 'resolve', 'axiom', 'auto_prove', 'decide', 'validate'),
                   suffix=r'\b'), Name.Builtin),
            (words(('Int', 'Num', 'Str', 'Bool', 'Any', 'Void', 'Never', 'Undef',
                    'Type', 'Effect', 'Prop', 'Row', 'Kind', 'Pure', 'AnyEffect',
                    'Array', 'Hash', 'ArrayRef', 'HashRef', 'ScalarRef', 'Tuple',
                    'TupleRef'), suffix=r'\b'), Keyword.Type),
            (r'[A-Z]\w*(?:::\w+)*\b', Name.Class),
            (r'->|=>|\.\.|[<>&|:]', Operator),
            inherit,
        ]
    }
