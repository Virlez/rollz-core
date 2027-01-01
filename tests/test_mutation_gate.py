import importlib.util
import pathlib
import unittest
P=pathlib.Path(__file__).resolve().parents[1]/'scripts/mutation_gate.py'
SPEC=importlib.util.spec_from_file_location('mutation_gate',P)
G=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(G)
class GateTests(unittest.TestCase):
    def test_equivalent_stays_in_raw_score_and_cannot_hide_new_survivor(self):
        rows=[('caught','caught'),('equivalent','missed')]
        ok=G.evaluate(rows,2,{'equivalent':'proof'},50)
        self.assertTrue(ok['passed']);self.assertEqual(ok['raw_mutation_score'],50)
        self.assertFalse(G.evaluate(rows,2,{'different':'not applicable'},50)['passed'])
        self.assertFalse(G.evaluate(rows,2,{'equivalent':'proof'},51)['passed'])
    def test_timeouts_are_distinct_and_infrastructure_fails(self):
        r=G.evaluate([('a','caught'),('b','timeout'),('c','unviable')],3,{},100)
        self.assertEqual((r['raw_mutation_score'],r['assertion_kill_score']),(100,50));self.assertTrue(r['passed'])
        self.assertFalse(G.evaluate([('a','infrastructure_error')],1,{},0)['passed'])
    def test_incomplete_duplicate_and_empty_fail_closed(self):
        for rows,expected in [([],1),([('a','caught'),('a','caught')],2),([],0)]:
            with self.assertRaises(ValueError):G.evaluate(rows,expected,{},0)
        self.assertTrue(G.evaluate([],0,{},0,allow_empty=True)['passed'])
    def test_no_coverage_and_runtime_errors_fail(self):
        payload={'files':{'js/a.mjs':{'mutants':[{'id':'1','location':{'start':{'line':1,'column':2}},'mutatorName':'Check','replacement':'false','status':'NoCoverage'},{'id':'2','location':{'start':{'line':3,'column':4}},'mutatorName':'Check','replacement':'true','status':'RuntimeError'}]}}}
        rows=G.js_results(payload);self.assertEqual([x[1] for x in rows],['no_coverage','infrastructure_error']);self.assertFalse(G.evaluate(rows,2,{},0)['passed'])
if __name__=='__main__':unittest.main()
