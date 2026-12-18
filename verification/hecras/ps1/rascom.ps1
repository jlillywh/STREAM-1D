# Calls HEC-RAS's controller with arguments it fills in (lists), which plain PowerShell cannot receive.
Add-Type -TypeDefinition @"
using System; using System.Reflection;
public static class RasCom {
  public static object[] Call(object com, string method, object[] args) {
    var mods = new ParameterModifier(args.Length);
    for (int i = 0; i < args.Length; i++) mods[i] = true;
    var result = com.GetType().InvokeMember(method, BindingFlags.InvokeMethod, null, com, args, new[] { mods }, null, null);
    var all = new object[args.Length + 1]; all[0] = result; Array.Copy(args, 0, all, 1, args.Length); return all;
  }
}
"@
