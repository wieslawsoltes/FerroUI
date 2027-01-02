/-!
  # FerroUI.VisualBasic.Syntax: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicSyntax.PublicItems

/-- `arrange.rs`: its 2 public items have different names. -/
theorem arrange_public_items : ([
    "Casing", "arrange_line"] : List String).Nodup := by
  decide

/-- `conditional.rs`: its 2 public items have different names. -/
theorem conditional_public_items : ([
    "ConstantValue", "apply"] : List String).Nodup := by
  decide

/-- `keyword.rs`: its 6 public items have different names. -/
theorem keyword_public_items : ([
    "Keyword", "Keyword::text", "Keyword::of", "Keyword::is_name", "Keyword::is_value",
    "Keyword::is_always_colored"] : List String).Nodup := by
  decide

/-- `lexer.rs`: its 6 public items have different names. -/
theorem lexer_public_items : ([
    "Symbol", "TokenKind", "Token", "Token::is", "Token::keyword", "tokens"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 9 public items have different names. -/
theorem lib_public_items : ([
    "Span", "Span::new", "Span::to", "Span::is_empty", "Span::contains", "Span::of", "SyntaxError", "fold",
    "is_same_name"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `tree.rs`: its 57 public items have different names. -/
theorem tree_public_items : ([
    "Name", "BasicType", "BasicType::name", "BasicType::of_sign", "TypeName", "TypeNameKind", "Module",
    "Module::procedures", "Module::procedure_at", "Module::attribute", "Options", "Attribute", "Access", "Item",
    "Variables", "Variable", "Resized", "Bounds", "Constants", "Constant", "TypeDeclaration", "Enumeration",
    "Declare", "Event", "DefaultTypes", "ProcedureKind", "ProcedureKind::text", "ProcedureKind::has_result",
    "Procedure", "Parameter", "Statement", "Target", "StatementKind", "Block", "If", "Branch", "Select", "Case",
    "CaseTest", "For", "ForEach", "Do", "OnError", "Resume", "PrintTarget", "Printed", "FileMode", "Open",
    "Expression", "ExpressionKind", "Argument", "Literal", "UnaryOperator", "BinaryOperator",
    "BinaryOperator::text", "BinaryOperator::is_comparison", "Expression::is_place"] : List String).Nodup := by
  decide

/-- `parser/declarations.rs`: its 6 public items have different names. -/
theorem parser_declarations_public_items : ([
    "Parser::module", "Parser::attribute", "Parser::variables", "Parser::bounds", "Parser::bound",
    "Parser::constants"] : List String).Nodup := by
  decide

/-- `parser/expressions.rs`: its 8 public items have different names. -/
theorem parser_expressions_public_items : ([
    "comparison", "Parser::expression", "Parser::postfix", "Parser::resized", "Parser::arguments",
    "Parser::type_name", "Parser::as_type", "Parser::string"] : List String).Nodup := by
  decide

/-- `parser/mod.rs`: its 8 public items have different names. -/
theorem parser_mod_public_items : ([
    "ParseOptions", "Failed", "Parser", "parse", "parse_statements", "parse_expression", "Parser::new",
    "Parser::whole_expression"] : List String).Nodup := by
  decide

/-- `parser/statements.rs`: its 3 public items have different names. -/
theorem parser_statements_public_items : ([
    "Parser::procedure_body", "Parser::outer_block", "Parser::statement"] : List String).Nodup := by
  decide

end FerroLean.Src.VisualBasic.FerroUIVisualBasicSyntax.PublicItems
