module.exports = grammar({
  name: 'apsa',

  extras: $ => [/\s/, $.line_comment, $.block_comment],

  word: $ => $.identifier,

  rules: {
    source_file: $ => seq(
      $.namespace_declaration,
      repeat($.import_declaration),
      repeat($._item),
    ),

    namespace_declaration: $ => seq('namespace', field('name', $.dotted_name), ';'),

    import_declaration: $ => seq('import', field('path', $.string), ';'),

    dotted_name: $ => seq($.identifier, repeat(seq('.', $.identifier))),

    _item: $ => choice(
      $.struct_declaration,
      $.table,
      $.enum_declaration,
      $.union,
      $.service,
      $.queue,
    ),

    annotation: $ => seq(
      '@',
      field('name', $.identifier),
      optional($.annotation_arguments),
    ),

    annotation_arguments: $ => seq('(', commaSep1($._annotation_value), ')'),

    _annotation_value: $ => choice($.dotted_name, $.string, $.number, $.kebab_name),

    kebab_name: $ => /[A-Za-z_][A-Za-z0-9_]*(-[A-Za-z_][A-Za-z0-9_]*)+/,

    type: $ => seq($._type_core, optional('?')),

    _type_core: $ => choice(
      $.primitive_type,
      $.str_type,
      $.list_type,
      $.vec_type,
      $.map_type,
      $.generic_type,
      $.named_type,
    ),

    primitive_type: $ => choice(
      'bool',
      'u8',
      'u16',
      'u32',
      'u64',
      'i8',
      'i16',
      'i32',
      'i64',
      'f32',
      'f64',
      'string',
      'bytes',
      'uuid',
      'time',
    ),

    str_type: $ => seq(
      'str',
      optional(seq('(', 'max', '=', field('max', $.number), ')')),
    ),

    list_type: $ => seq('[', $.type, ']'),

    vec_type: $ => seq(
      'vec',
      '<',
      $.type,
      ',',
      'max',
      '=',
      field('max', $.number),
      '>',
    ),

    map_type: $ => seq('{', $.type, ':', $.type, '}'),

    named_type: $ => $.dotted_name,

    generic_type: $ => seq($.dotted_name, '<', commaSep1($.type), '>'),

    default_value: $ => choice(
      $.number,
      $.string,
      $.dotted_name,
      $.boolean,
      'default',
    ),

    boolean: $ => choice('true', 'false'),

    field: $ => seq(
      repeat($.annotation),
      field('id', $.number),
      ':',
      field('name', $.identifier),
      ':',
      field('type', $.type),
      optional(seq('=', field('default', $.default_value))),
      ';',
    ),

    struct_declaration: $ => seq(
      repeat($.annotation),
      'struct',
      field('name', $.identifier),
      '{',
      repeat($._struct_member),
      '}',
    ),

    _struct_member: $ => choice(
      $.field,
      $.reserved,
    ),

    table: $ => seq(
      repeat($.annotation),
      'table',
      field('name', $.identifier),
      'pk',
      '=',
      field('primary_key', $.identifier),
      '{',
      repeat($._table_member),
      '}',
    ),

    _table_member: $ => choice(
      $.field,
      $.reserved,
      $.reference,
      $.index,
      $.bucket,
    ),

    reserved: $ => seq('reserved', commaSep1($.number), ';'),

    reference: $ => seq(
      'reference',
      field('field', $.identifier),
      'to',
      field('table', $.dotted_name),
      '(',
      field('key', $.identifier),
      ')',
      optional('cascade'),
      ';',
    ),

    index: $ => seq(
      'index',
      field('name', $.identifier),
      '(',
      commaSep1($.index_key),
      ')',
      optional('unique'),
      ';',
    ),

    index_key: $ => seq(
      field('field', $.identifier),
      optional(seq('[', ']')),
    ),

    bucket: $ => seq(
      'bucket',
      field('name', $.identifier),
      'key',
      '=',
      field('key', $.identifier),
      optional(seq('max', '=', field('max', $.number))),
      ';',
    ),

    enum_declaration: $ => seq(
      repeat($.annotation),
      'enum',
      field('name', $.identifier),
      ':',
      field('backing', $.backing_type),
      '{',
      commaSep($.enum_variant),
      '}',
    ),

    backing_type: $ => choice('u8', 'u16', 'u32'),

    enum_variant: $ => seq(
      repeat($.annotation),
      field('name', $.identifier),
      '=',
      field('value', $.number),
    ),

    union: $ => seq(
      repeat($.annotation),
      'union',
      field('name', $.identifier),
      '{',
      repeat($.union_variant),
      '}',
    ),

    union_variant: $ => seq(
      repeat($.annotation),
      field('id', $.number),
      ':',
      field('name', $.identifier),
      '{',
      repeat($.field),
      '}',
      optional(';'),
    ),

    service: $ => seq(
      repeat($.annotation),
      'service',
      field('name', $.identifier),
      '{',
      repeat($.rpc),
      '}',
    ),

    rpc: $ => seq(
      repeat($.annotation),
      'rpc',
      field('name', $.identifier),
      '@',
      field('ordinal', $.number),
      '(',
      field('input', $.type),
      ')',
      '->',
      field('output', $.type),
      optional(seq('throws', field('throws', $.type))),
      ';',
    ),

    queue: $ => seq(
      repeat($.annotation),
      'queue',
      field('name', $.identifier),
      '{',
      repeat($.job),
      '}',
    ),

    job: $ => seq(
      repeat($.annotation),
      'job',
      field('name', $.identifier),
      '@',
      field('ordinal', $.number),
      '{',
      repeat($.field),
      '}',
      optional(';'),
    ),

    identifier: $ => /[A-Za-z_][A-Za-z0-9_]*/,

    number: $ => /[0-9]+(\.[0-9]+)?[A-Za-z]*/,

    string: $ => /"([^"\\]|\\.)*"/,

    line_comment: $ => token(seq('//', /.*/)),

    block_comment: $ => token(seq('/*', /[^*]*\*+([^/*][^*]*\*+)*/, '/')),
  },
});

function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)));
}

function commaSep(rule) {
  return optional(seq(rule, repeat(seq(',', rule)), optional(',')));
}
