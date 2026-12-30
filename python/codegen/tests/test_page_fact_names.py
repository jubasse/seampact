"""The attribute of each page fact the runtime reads is the one the generators' naming rule gives."""

from seampact.codegen.names import member_identifier
from seampact.codegen.runtime.page_facts import PAGE_FACT_ATTRIBUTES
from seampact.ir.model import HandlerResultMember


def test_each_page_fact_attribute_is_the_one_the_member_naming_rule_gives() -> None:
    # `complete` is refused by name by every target, so no page class holds it.
    served_facts = [fact for fact in HandlerResultMember if fact is not HandlerResultMember.COMPLETE]

    assert {fact.value: member_identifier(fact.value) for fact in served_facts} == PAGE_FACT_ATTRIBUTES
